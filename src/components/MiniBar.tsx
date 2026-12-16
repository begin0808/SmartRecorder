import React from "react";
import { Maximize2, Mic, MicOff, Pause, Play, Scissors, Square } from "lucide-react";
import { formatDuration, type AudioTelemetry } from "../types";

interface MiniBarProps {
  telemetry: AudioTelemetry;
  micActive: boolean;
  micMuted: boolean;
  onToggleMicMuted: () => void;
  onStart: () => void;
  onStop: () => void;
  onTogglePause: () => void;
  onManualSplit: () => void;
  onExpand: () => void;
}

export const MiniBar: React.FC<MiniBarProps> = ({
  telemetry,
  micActive,
  micMuted,
  onToggleMicMuted,
  onStart,
  onStop,
  onTogglePause,
  onManualSplit,
  onExpand,
}) => {
  const { phase, elapsedSecs, bars, segmentIndex, timerRemainingSecs } = telemetry;
  const isActive = phase !== "idle";

  const miniBars = Array.from({ length: 8 }, (_, i) => {
    const v = bars[i * 4] ?? 0;
    return Math.max(0.16, phase === "recording" || phase === "waiting_for_audio" ? v : 0.16);
  });

  return (
    <div
      data-tauri-drag-region
      className="h-full w-full rounded-2xl bg-[#FCF9F4] border border-[#E2D5C4] px-3 flex items-center justify-between gap-2 shadow-xl"
    >
      {/* Left: status + mini equalizer + timer */}
      <div data-tauri-drag-region className="flex items-center gap-2 min-w-0">
        <div
          className={`h-2.5 w-2.5 rounded-full shrink-0 ${
            phase === "recording"
              ? "bg-[#EA584D] animate-rec-pulse"
              : phase === "waiting_for_audio"
                ? "bg-amber-500 animate-standby-pulse"
                : phase === "paused"
                  ? "bg-sky-500"
                  : "bg-[#C2B3A1]"
          }`}
        />

        <div className="flex items-center gap-[2px] h-5 shrink-0 pointer-events-none">
          {miniBars.map((val, idx) => (
            <div
              key={idx}
              className={`w-[2.5px] rounded-full transition-all duration-75 ${
                phase === "recording"
                  ? "bg-[#EA584D]"
                  : phase === "waiting_for_audio"
                    ? "bg-amber-500"
                    : "bg-[#CFC2B2]"
              }`}
              style={{ height: `${Math.round(val * 18)}px` }}
            />
          ))}
        </div>

        <div data-tauri-drag-region className="flex items-baseline gap-1.5">
          <span className="font-mono text-sm font-bold text-[#2B241D] tabular-nums">
            {formatDuration(elapsedSecs)}
          </span>
          {isActive && segmentIndex > 0 && (
            <span className="text-[10px] font-mono font-semibold text-[#C93F35] bg-[#FFF0EB] border border-[#F6C8BC] px-1.5 rounded-full">
              #{segmentIndex}
            </span>
          )}
          {isActive && timerRemainingSecs != null && (
            <span className="text-[10px] font-mono font-semibold text-amber-800 bg-amber-100 px-1.5 rounded-full">
              -{formatDuration(timerRemainingSecs)}
            </span>
          )}
        </div>
      </div>

      {/* Right: compact controls */}
      <div className="flex items-center gap-1 shrink-0">
        {!isActive ? (
          <button
            type="button"
            onClick={onStart}
            className="h-8 px-3 rounded-full bg-gradient-to-r from-[#EA584D] to-[#F4804B] hover:brightness-105 text-white text-xs font-semibold transition-all cursor-pointer shadow-sm"
          >
            開始錄音
          </button>
        ) : (
          <>
            {micActive && (
              <button
                type="button"
                onClick={onToggleMicMuted}
                className={`h-8 w-8 rounded-full flex items-center justify-center transition-colors cursor-pointer ${
                  micMuted
                    ? "bg-rose-100 text-rose-700"
                    : "bg-[#F2E9DE] hover:bg-[#E7DACB] text-[#4A3F35]"
                }`}
                title={micMuted ? "取消麥克風靜音" : "麥克風靜音"}
              >
                {micMuted ? <MicOff className="w-3.5 h-3.5" /> : <Mic className="w-3.5 h-3.5" />}
              </button>
            )}
            <button
              type="button"
              onClick={onTogglePause}
              className="h-8 w-8 rounded-full bg-[#F2E9DE] hover:bg-[#E7DACB] text-[#4A3F35] flex items-center justify-center transition-colors cursor-pointer"
              title={phase === "paused" ? "繼續" : "暫停"}
            >
              {phase === "paused" ? (
                <Play className="w-3.5 h-3.5 translate-x-[0.5px]" />
              ) : (
                <Pause className="w-3.5 h-3.5" />
              )}
            </button>
            <button
              type="button"
              onClick={onManualSplit}
              className="h-8 w-8 rounded-full bg-amber-100 hover:bg-amber-200 text-amber-800 flex items-center justify-center transition-colors cursor-pointer"
              title="立即切段存檔"
            >
              <Scissors className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={onStop}
              className="h-8 w-8 rounded-full bg-[#EA584D] hover:bg-[#DC483D] text-white flex items-center justify-center transition-colors cursor-pointer shadow-sm"
              title="停止並存檔"
            >
              <Square className="w-3.5 h-3.5 fill-current" />
            </button>
          </>
        )}

        <button
          type="button"
          onClick={onExpand}
          className="h-8 w-8 rounded-full text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F2E9DE] flex items-center justify-center transition-colors cursor-pointer ml-0.5"
          title="展開完整視窗"
        >
          <Maximize2 className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
