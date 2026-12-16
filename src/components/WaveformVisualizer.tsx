import React, { useEffect, useRef } from "react";
import type { EnginePhase } from "../types";

interface WaveformVisualizerProps {
  bars: number[];
  rmsDb: number;
  thresholdDb: number;
  phase: EnginePhase;
  silenceCountdownSecs: number;
  autoSplitEnabled: boolean;
}

export const WaveformVisualizer: React.FC<WaveformVisualizerProps> = ({
  bars,
  rmsDb,
  thresholdDb,
  phase,
  silenceCountdownSecs,
  autoSplitEnabled,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const smoothedRef = useRef<number[]>(new Array(32).fill(0));
  const targetBarsRef = useRef<number[]>(bars);
  const phaseRef = useRef<EnginePhase>(phase);

  targetBarsRef.current = bars;
  phaseRef.current = phase;

  useEffect(() => {
    let rafId = 0;
    const render = () => {
      const canvas = canvasRef.current;
      if (canvas) {
        const dpr = window.devicePixelRatio || 1;
        const rect = canvas.getBoundingClientRect();
        if (
          canvas.width !== Math.round(rect.width * dpr) ||
          canvas.height !== Math.round(rect.height * dpr)
        ) {
          canvas.width = Math.round(rect.width * dpr);
          canvas.height = Math.round(rect.height * dpr);
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.save();
          ctx.scale(dpr, dpr);
          const w = rect.width;
          const h = rect.height;
          ctx.clearRect(0, 0, w, h);

          const count = 32;
          const gap = 4;
          const barW = Math.max(2.5, (w - gap * (count - 1)) / count);
          const centerY = h / 2;
          const currentPhase = phaseRef.current;
          const target = targetBarsRef.current;

          // Subtle warm center baseline
          ctx.strokeStyle = "rgba(180, 150, 120, 0.2)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(0, centerY);
          ctx.lineTo(w, centerY);
          ctx.stroke();

          for (let i = 0; i < count; i++) {
            const raw = currentPhase === "idle" || currentPhase === "paused" ? 0 : (target[i] ?? 0);
            const prev = smoothedRef.current[i] ?? 0;
            const factor = raw > prev ? 0.42 : 0.16;
            const val = prev + (raw - prev) * factor;
            smoothedRef.current[i] = val;

            const idleHint =
              currentPhase === "waiting_for_audio"
                ? 0.06 + 0.035 * Math.sin(Date.now() * 0.004 + i * 0.35)
                : 0.04;
            const visualVal = Math.max(idleHint, val);
            const barH = Math.max(4, visualVal * (h - 14));
            const x = i * (barW + gap);
            const y = centerY - barH / 2;

            const grad = ctx.createLinearGradient(x, y, x, y + barH);
            if (currentPhase === "recording") {
              grad.addColorStop(0, "#EA584D");
              grad.addColorStop(0.5, "#F27457");
              grad.addColorStop(1, "#F59E0B");
            } else if (currentPhase === "waiting_for_audio") {
              grad.addColorStop(0, "#F59E0B");
              grad.addColorStop(1, "#FBBF24");
            } else {
              grad.addColorStop(0, "rgba(185, 165, 145, 0.55)");
              grad.addColorStop(1, "rgba(210, 192, 174, 0.35)");
            }

            ctx.fillStyle = grad;
            ctx.beginPath();
            const r = Math.min(barW / 2, barH / 2);
            ctx.roundRect(x, y, barW, barH, r);
            ctx.fill();
          }
          ctx.restore();
        }
      }
      rafId = requestAnimationFrame(render);
    };
    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const dbToPct = (db: number) => Math.max(0, Math.min(100, ((db + 70) / 70) * 100));
  const levelPct = phase === "idle" ? 0 : dbToPct(rmsDb);
  const threshPct = dbToPct(thresholdDb);
  const aboveThreshold = rmsDb >= thresholdDb && phase !== "idle";

  return (
    <div className="relative flex flex-col gap-2">
      {/* Canvas Waveform */}
      <div className="relative h-16 w-full rounded-xl bg-gradient-to-b from-[#FDF8F2] to-[#F7EFE4] border border-[#EAE0D3] px-3 py-1.5 overflow-hidden">
        <canvas ref={canvasRef} className="w-full h-full block" />

        {phase === "recording" && autoSplitEnabled && silenceCountdownSecs > 0.05 && (
          <div className="absolute top-2 right-2.5 flex items-center gap-1.5 rounded-full bg-amber-100/95 border border-amber-300 px-2.5 py-0.5 text-[11px] font-medium text-amber-800 shadow-sm">
            <span className="h-1.5 w-1.5 rounded-full bg-amber-500 animate-pulse" />
            靜音分段倒數 {silenceCountdownSecs.toFixed(1)}s
          </div>
        )}

        {phase === "waiting_for_audio" && (
          <div className="absolute top-2 right-2.5 flex items-center gap-1.5 rounded-full bg-amber-100/95 border border-amber-300 px-2.5 py-0.5 text-[11px] font-medium text-amber-800 shadow-sm">
            <span className="h-1.5 w-1.5 rounded-full bg-amber-500 animate-ping" />
            偵測聲音中，按下播放即自動起錄
          </div>
        )}
      </div>

      {/* dB Meter + Silence Threshold Marker */}
      <div className="flex items-center gap-2.5 px-0.5">
        <span className="text-[11px] font-mono text-[#7C6E60] w-12 shrink-0">
          {phase === "idle" ? "-- dB" : `${rmsDb.toFixed(0)} dB`}
        </span>
        <div className="relative flex-1 h-2.5 rounded-full bg-[#EFE6DA] overflow-visible">
          <div
            className={`h-full rounded-full transition-all duration-75 ${
              aboveThreshold
                ? "bg-gradient-to-r from-emerald-500 via-amber-400 to-[#EA584D]"
                : "bg-[#C8B9A6]"
            }`}
            style={{ width: `${levelPct}%` }}
          />
          <div
            className="absolute -top-1 bottom-[-4px] w-0.5 bg-amber-600 shadow-[0_0_5px_rgba(217,119,6,0.5)] pointer-events-none"
            style={{ left: `${threshPct}%` }}
            title={`靜音門檻: ${thresholdDb} dB`}
          />
        </div>
        <span className="text-[11px] font-mono text-amber-700 font-medium w-16 text-right shrink-0">
          門檻 {thresholdDb}dB
        </span>
      </div>
    </div>
  );
};
