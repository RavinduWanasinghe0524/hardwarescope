import { useEffect, useState } from "react";
import {
  Check,
  Copy,
  Download,
  FileCode2,
  FileJson,
  FileSpreadsheet,
  ShieldCheck,
  X,
} from "lucide-react";
import {
  createDefaultRedactionOptions,
  generateExportPreview,
  saveExportFile,
} from "../lib/tauri";
import type {
  ExportFormat,
  ExportPreview,
  ExportRedactionOptions,
} from "../types/hardware";
import { formatBytes } from "./formatters";

export interface ExportModalProps {
  isOpen: boolean;
  onClose: () => void;
  windowMinutes?: number;
}

const FORMAT_OPTIONS: Array<{
  value: ExportFormat;
  label: string;
  icon: typeof FileJson;
}> = [
  { value: "Json", label: "JSON", icon: FileJson },
  { value: "Csv", label: "CSV", icon: FileSpreadsheet },
  { value: "Html", label: "HTML", icon: FileCode2 },
];

const WINDOW_OPTIONS = [
  { value: 15, label: "15m" },
  { value: 60, label: "1h" },
  { value: 360, label: "6h" },
  { value: 1440, label: "24h" },
];

/**
 * Privacy-first export & redaction preview modal.
 * Serial numbers and hostname are excluded by default before saving or copying.
 */
export function ExportModal({
  isOpen,
  onClose,
  windowMinutes = 60,
}: ExportModalProps) {
  const [format, setFormat] = useState<ExportFormat>("Json");
  const [selectedWindow, setSelectedWindow] = useState<number>(windowMinutes);
  const [redaction, setRedaction] = useState<ExportRedactionOptions>(() =>
    createDefaultRedactionOptions(),
  );
  const [preview, setPreview] = useState<ExportPreview | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setSelectedWindow(windowMinutes);
  }, [isOpen, windowMinutes]);

  useEffect(() => {
    if (!isOpen) return;

    let cancelled = false;
    setLoading(true);
    setError(null);
    setSaveMessage(null);

    generateExportPreview(format, redaction, selectedWindow)
      .then((result) => {
        if (!cancelled) {
          setPreview(result);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(
            err instanceof Error
              ? err.message
              : "Failed to generate export preview.",
          );
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen, format, redaction, selectedWindow]);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, onClose]);

  if (!isOpen) {
    return null;
  }

  const toggleOption = (key: keyof ExportRedactionOptions) => {
    setRedaction((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const handleCopy = async () => {
    if (!preview) return;
    try {
      await navigator.clipboard.writeText(preview.content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setError("Clipboard access was blocked by the browser or system.");
    }
  };

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    setSaveMessage(null);
    try {
      const result = await saveExportFile(format, redaction, selectedWindow);
      setSaveMessage(
        `Saved ${result.path} (${formatBytes(result.bytes_written)})`,
      );
    } catch (err: unknown) {
      setError(
        err instanceof Error ? err.message : "Failed to save export file.",
      );
    } finally {
      setSaving(false);
    }
  };

  const redactedCount = preview?.redacted_fields.length ?? 0;

  return (
    <div
      className="hs-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="hs-export-modal-title"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div className="hs-modal">
        <div className="hs-modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <ShieldCheck size={19} style={{ color: "var(--accent-primary)" }} />
            <div>
              <h2 id="hs-export-modal-title" className="hs-modal-title">
                Export Diagnostic Report
              </h2>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Offline local export with privacy redaction preview before saving
              </div>
            </div>
          </div>
          <button
            type="button"
            className="hs-btn hs-btn-ghost hs-btn-icon"
            onClick={onClose}
            aria-label="Close export modal"
          >
            <X size={16} />
          </button>
        </div>

        <div className="hs-modal-body">
          <div className="hs-export-controls">
            <div>
              <div className="hs-export-section-label">Export Format</div>
              <div className="hs-format-tabs" role="tablist" aria-label="Export format">
                {FORMAT_OPTIONS.map(({ value, label, icon: Icon }) => (
                  <button
                    key={value}
                    type="button"
                    role="tab"
                    aria-selected={format === value}
                    className={`hs-format-tab ${format === value ? "is-active" : ""}`}
                    onClick={() => setFormat(value)}
                  >
                    <span
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 5,
                      }}
                    >
                      <Icon size={13} />
                      {label}
                    </span>
                  </button>
                ))}
              </div>

              <div className="hs-export-section-label" style={{ marginTop: 12 }}>
                Summary Window
              </div>
              <div className="hs-format-tabs">
                {WINDOW_OPTIONS.map((opt) => (
                  <button
                    key={opt.value}
                    type="button"
                    className={`hs-format-tab ${selectedWindow === opt.value ? "is-active" : ""}`}
                    onClick={() => setSelectedWindow(opt.value)}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <div className="hs-export-section-label">
                Privacy Redaction Options
              </div>
              <div className="hs-checkbox-grid">
                <label className="hs-checkbox-row">
                  <input
                    type="checkbox"
                    checked={redaction.exclude_serial_numbers}
                    onChange={() => toggleOption("exclude_serial_numbers")}
                  />
                  <span>Exclude serial numbers</span>
                </label>

                <label className="hs-checkbox-row">
                  <input
                    type="checkbox"
                    checked={redaction.exclude_hostname}
                    onChange={() => toggleOption("exclude_hostname")}
                  />
                  <span>Exclude hostname</span>
                </label>

                <label className="hs-checkbox-row">
                  <input
                    type="checkbox"
                    checked={redaction.exclude_volume_paths}
                    onChange={() => toggleOption("exclude_volume_paths")}
                  />
                  <span>Exclude volume paths</span>
                </label>

                <label className="hs-checkbox-row">
                  <input
                    type="checkbox"
                    checked={redaction.exclude_process_names}
                    onChange={() => toggleOption("exclude_process_names")}
                  />
                  <span>Exclude process names</span>
                </label>
              </div>
              <div
                style={{
                  marginTop: 10,
                  fontSize: 12,
                  color: "var(--text-secondary)",
                }}
              >
                {redactedCount > 0 ? (
                  <>
                    <strong style={{ color: "var(--status-normal-text)" }}>
                      {redactedCount} redacted{" "}
                      {redactedCount === 1 ? "field group" : "field groups"}:
                    </strong>{" "}
                    <span className="mono">
                      {preview?.redacted_fields.join(", ")}
                    </span>
                  </>
                ) : (
                  <span style={{ color: "var(--status-attention-text)" }}>
                    No fields redacted — serial numbers and hostname may be
                    included in this export.
                  </span>
                )}
              </div>
            </div>
          </div>

          {error ? (
            <div className="hs-banner hs-banner--warning">{error}</div>
          ) : null}

          {saveMessage ? (
            <div className="hs-banner hs-banner--info">{saveMessage}</div>
          ) : null}

          <div className="hs-preview-box">
            <div className="hs-preview-box-bar">
              <span>
                Preview:{" "}
                <strong className="mono">
                  {preview?.suggested_filename ?? "Generating..."}
                </strong>
              </span>
              <span className="tabular-nums">
                {loading
                  ? "Updating preview..."
                  : preview
                    ? `${redactedCount} redacted · ${formatBytes(new TextEncoder().encode(preview.content).byteLength)}`
                    : ""}
              </span>
            </div>
            <pre className="hs-preview-code">
              {loading && !preview
                ? "Generating redacted report preview..."
                : (preview?.content ?? "")}
            </pre>
          </div>
        </div>

        <div className="hs-modal-footer">
          <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
            100% local file generation — HardwareScope never uploads telemetry.
          </span>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <button
              type="button"
              className="hs-btn"
              onClick={handleCopy}
              disabled={!preview || loading}
            >
              {copied ? <Check size={14} /> : <Copy size={14} />}
              <span>{copied ? "Copied" : "Copy"}</span>
            </button>
            <button
              type="button"
              className="hs-btn hs-btn-primary"
              onClick={handleSave}
              disabled={!preview || loading || saving}
            >
              <Download size={14} />
              <span>{saving ? "Saving..." : "Save Report"}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
