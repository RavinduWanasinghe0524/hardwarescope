import { useId, useMemo } from "react";
import {
  Area,
  AreaChart,
  CartesianGrid,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { HistoryPoint } from "../types/hardware";

export interface HistoryChartProps {
  title?: string;
  data: HistoryPoint[];
  unit: string;
  color?: string;
  height?: number;
  limitValue?: number | null;
  emptyMessage?: string;
}

interface ChartDatum {
  timestamp_ms: number;
  value: number | null;
  min_value: number | null;
  max_value: number | null;
}

function formatAxisTime(timestampMs: number, multiDay: boolean): string {
  const date = new Date(timestampMs);
  if (multiDay) {
    return date.toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    });
  }
  return date.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function formatMetricValue(val: number, unit: string): string {
  const rounded = Math.round(val * 10) / 10;
  const text = rounded.toFixed(rounded % 1 === 0 ? 0 : 1);
  if (!unit) return text;
  if (unit === "%") return `${text}%`;
  return `${text} ${unit}`;
}

interface CustomTooltipProps {
  active?: boolean;
  payload?: Array<{ payload: ChartDatum }>;
  unit: string;
}

function ChartTooltip({ active, payload, unit }: CustomTooltipProps) {
  if (!active || !payload || payload.length === 0) {
    return null;
  }
  const point = payload[0]?.payload;
  if (!point) return null;

  const formattedTime = new Date(point.timestamp_ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });

  return (
    <div className="hs-chart-tooltip">
      <div className="hs-chart-tooltip-time">{formattedTime}</div>
      <div className="hs-chart-tooltip-val">
        {point.value != null
          ? formatMetricValue(point.value, unit)
          : "Unavailable"}
      </div>
      {point.min_value != null && point.max_value != null ? (
        <div className="hs-chart-tooltip-time" style={{ marginTop: 3, marginBottom: 0 }}>
          Range: {formatMetricValue(point.min_value, unit)} –{" "}
          {formatMetricValue(point.max_value, unit)}
        </div>
      ) : null}
    </div>
  );
}

/**
 * Responsive telemetry history chart built on Recharts.
 * Never fills missing or unavailable readings with zero; gaps remain gaps.
 */
export function HistoryChart({
  title,
  data,
  unit,
  color = "var(--accent-primary)",
  height = 200,
  limitValue = null,
  emptyMessage = "No historical samples recorded for this interval yet.",
}: HistoryChartProps) {
  const rawId = useId();
  const gradientId = `hs-grad-${rawId.replace(/[^a-zA-Z0-9_-]/g, "")}`;

  const { chartData, validValues, multiDay } = useMemo(() => {
    const mapped: ChartDatum[] = data.map((p) => {
      const valid =
        p.availability === "Available" &&
        p.value !== null &&
        Number.isFinite(p.value);
      return {
        timestamp_ms: p.timestamp_ms,
        value: valid ? p.value : null,
        min_value: valid ? p.min_value : null,
        max_value: valid ? p.max_value : null,
      };
    });

    const values = mapped
      .map((d) => d.value)
      .filter((v): v is number => v !== null);

    const spanMs =
      mapped.length >= 2
        ? mapped[mapped.length - 1].timestamp_ms - mapped[0].timestamp_ms
        : 0;

    return {
      chartData: mapped,
      validValues: values,
      multiDay: spanMs > 24 * 3600_000,
    };
  }, [data]);

  const latestVal =
    validValues.length > 0 ? validValues[validValues.length - 1] : null;
  const maxVal = validValues.length > 0 ? Math.max(...validValues) : null;

  const yDomain = useMemo<[number, number] | ["auto", "auto"]>(() => {
    if (unit === "%") {
      return [0, 100];
    }
    if (validValues.length === 0) {
      return ["auto", "auto"];
    }
    const localMax = Math.max(
      ...validValues,
      limitValue != null && Number.isFinite(limitValue) ? limitValue : 0,
    );
    const localMin = Math.min(...validValues);
    const paddedMax = localMax <= 0 ? 10 : Math.ceil(localMax * 1.15);
    const paddedMin = localMin >= 0 ? 0 : Math.floor(localMin * 1.15);
    return [paddedMin, paddedMax];
  }, [unit, validValues, limitValue]);

  return (
    <div className="hs-chart-card">
      {title ? (
        <div className="hs-chart-header">
          <h4 className="hs-chart-title">{title}</h4>
          {latestVal !== null && maxVal !== null ? (
            <span className="hs-chart-meta">
              Latest: {formatMetricValue(latestVal, unit)} · Peak:{" "}
              {formatMetricValue(maxVal, unit)}
            </span>
          ) : null}
        </div>
      ) : null}

      {validValues.length === 0 ? (
        <div className="hs-chart-empty" style={{ height }}>
          <span>{emptyMessage}</span>
        </div>
      ) : (
        <div style={{ width: "100%", height }}>
          <ResponsiveContainer width="100%" height="100%">
            <AreaChart
              data={chartData}
              margin={{ top: 8, right: 12, left: -12, bottom: 2 }}
            >
              <defs>
                <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor={color} stopOpacity={0.3} />
                  <stop offset="95%" stopColor={color} stopOpacity={0.02} />
                </linearGradient>
              </defs>
              <CartesianGrid
                stroke="var(--chart-grid)"
                strokeDasharray="3 3"
                vertical={false}
              />
              <XAxis
                dataKey="timestamp_ms"
                type="number"
                scale="time"
                domain={["dataMin", "dataMax"]}
                tickFormatter={(ts: number) => formatAxisTime(ts, multiDay)}
                stroke="var(--chart-axis)"
                tick={{ fontSize: 11, fill: "var(--chart-axis)" }}
                tickLine={false}
                axisLine={false}
                minTickGap={34}
              />
              <YAxis
                domain={yDomain}
                stroke="var(--chart-axis)"
                tick={{ fontSize: 11, fill: "var(--chart-axis)" }}
                tickLine={false}
                axisLine={false}
                width={48}
                tickFormatter={(val: number) =>
                  unit === "%" ? `${Math.round(val)}%` : `${Math.round(val)}`
                }
              />
              <Tooltip content={<ChartTooltip unit={unit} />} />
              {limitValue != null && Number.isFinite(limitValue) ? (
                <ReferenceLine
                  y={limitValue}
                  stroke="var(--status-warning)"
                  strokeDasharray="4 4"
                  label={{
                    value: `Limit ${formatMetricValue(limitValue, unit)}`,
                    position: "insideTopRight",
                    fill: "var(--status-warning-text)",
                    fontSize: 11,
                  }}
                />
              ) : null}
              <Area
                type="monotone"
                dataKey="value"
                stroke={color}
                strokeWidth={2}
                fill={`url(#${gradientId})`}
                connectNulls={false}
                isAnimationActive={false}
                dot={validValues.length <= 2 ? { r: 3.5, fill: color } : false}
                activeDot={{ r: 4.5, strokeWidth: 0, fill: color }}
              />
            </AreaChart>
          </ResponsiveContainer>
        </div>
      )}
    </div>
  );
}
