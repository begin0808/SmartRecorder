import React, { useMemo, useState } from "react";
import {
  AppWindow,
  Check,
  Mic,
  MicOff,
  MonitorSpeaker,
  RefreshCw,
  Search,
  Volume2,
  X,
} from "lucide-react";
import type { AudioAppInfo, MicDeviceInfo, SourceMode } from "../types";

interface SourceSelectorProps {
  sourceMode: SourceMode;
  onChangeMode: (mode: SourceMode) => void;
  apps: AudioAppInfo[];
  selectedPid: number | null;
  onSelectApp: (app: AudioAppInfo) => void;
  onRefreshApps: () => void;
  loadingApps: boolean;
  mics: MicDeviceInfo[];
  includeMic: boolean;
  onToggleIncludeMic: (val: boolean) => void;
  selectedMicId: string | null;
  onSelectMic: (id: string) => void;
  micGain: number;
  onChangeMicGain: (gain: number) => void;
  micMuted: boolean;
  onToggleMicMuted: () => void;
  onRefreshMics: () => void;
  loadingMics: boolean;
  disabled: boolean;
}

export const SourceSelector: React.FC<SourceSelectorProps> = ({
  sourceMode,
  onChangeMode,
  apps,
  selectedPid,
  onSelectApp,
  onRefreshApps,
  loadingApps,
  mics,
  includeMic,
  onToggleIncludeMic,
  selectedMicId,
  onSelectMic,
  micGain,
  onChangeMicGain,
  micMuted,
  onToggleMicMuted,
  onRefreshMics,
  loadingMics,
  disabled,
}) => {
  const [query, setQuery] = useState("");

  const filteredApps = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return apps;
    return apps.filter(
      (a) =>
        a.displayName.toLowerCase().includes(q) ||
        a.exeName.toLowerCase().includes(q) ||
        a.windowTitle.toLowerCase().includes(q) ||
        a.windowTitles.some((t) => t.toLowerCase().includes(q))
    );
  }, [apps, query]);

  const gainPct = Math.round(micGain * 100);

  return (
    <div className="rounded-2xl bg-white border border-[#EAE0D3] p-3 shadow-[0_2px_10px_rgba(120,85,50,0.05)] flex flex-col gap-2.5 flex-1 min-h-0">
      {/* 3-Mode Segmented Toggle */}
      <div className="grid grid-cols-3 gap-1 rounded-xl bg-[#F5EDE3] p-1 border border-[#EAE0D3] shrink-0">
        <button
          type="button"
          disabled={disabled}
          onClick={() => onChangeMode("app")}
          className={`flex items-center justify-center gap-1 rounded-lg py-1.5 text-xs font-semibold transition-all ${
            sourceMode === "app"
              ? "bg-gradient-to-r from-[#EA584D] to-[#F4804B] text-white shadow-sm"
              : "text-[#6E6053] hover:text-[#2B241D]"
          } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`}
        >
          <AppWindow className="w-3.5 h-3.5 shrink-0" />
          指定 App
        </button>
        <button
          type="button"
          disabled={disabled}
          onClick={() => onChangeMode("system")}
          className={`flex items-center justify-center gap-1 rounded-lg py-1.5 text-xs font-semibold transition-all ${
            sourceMode === "system"
              ? "bg-gradient-to-r from-[#EA584D] to-[#F4804B] text-white shadow-sm"
              : "text-[#6E6053] hover:text-[#2B241D]"
          } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`}
        >
          <MonitorSpeaker className="w-3.5 h-3.5 shrink-0" />
          全系統聲音
        </button>
        <button
          type="button"
          disabled={disabled}
          onClick={() => onChangeMode("mic")}
          className={`flex items-center justify-center gap-1 rounded-lg py-1.5 text-xs font-semibold transition-all ${
            sourceMode === "mic"
              ? "bg-gradient-to-r from-[#EA584D] to-[#F4804B] text-white shadow-sm"
              : "text-[#6E6053] hover:text-[#2B241D]"
          } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`}
        >
          <Mic className="w-3.5 h-3.5 shrink-0" />
          純麥克風
        </button>
      </div>

      {/* Mode 1: Specific App Picker */}
      {sourceMode === "app" && (
        <div className="flex flex-col gap-2 flex-1 min-h-0">
          <div className="flex items-center gap-1.5 shrink-0">
            <div className="relative flex-1">
              <Search className="w-3.5 h-3.5 text-[#9A8B7C] absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                type="text"
                disabled={disabled}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="搜尋應用程式或視窗名稱..."
                className="w-full rounded-lg bg-[#FAF6F0] border border-[#E6DACB] pl-8 pr-7 py-1.5 text-xs text-[#2B241D] placeholder:text-[#A39485] focus:outline-none focus:border-[#EA584D] transition-colors"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery("")}
                  className="absolute right-2 top-1/2 -translate-y-1/2 text-[#9A8B7C] hover:text-[#2B241D] cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              )}
            </div>
            <button
              type="button"
              disabled={disabled || loadingApps}
              onClick={onRefreshApps}
              className="flex items-center gap-1 rounded-lg bg-[#F5EDE3] hover:bg-[#EDE1D3] border border-[#E6DACB] px-2.5 py-1.5 text-xs font-medium text-[#5C4F43] transition-colors cursor-pointer disabled:opacity-40 shrink-0"
              title="重新掃描執行中的應用程式"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${loadingApps ? "animate-spin" : ""}`} />
              重新整理
            </button>
          </div>

          <div className="flex-1 min-h-0 overflow-y-auto rounded-xl bg-[#FAF6F0] border border-[#EAE0D3] p-1.5 flex flex-col gap-1">
            {filteredApps.length === 0 ? (
              <div className="h-full flex items-center justify-center text-xs text-[#8C7D6E]">
                {query ? `找不到符合「${query}」的應用程式` : "找不到執行中的應用程式，請點擊重新整理"}
              </div>
            ) : (
              filteredApps.map((app) => {
                const selected = app.pid === selectedPid;
                return (
                  <button
                    key={app.pid}
                    type="button"
                    disabled={disabled}
                    onClick={() => onSelectApp(app)}
                    className={`w-full text-left rounded-lg px-2.5 py-1.5 flex items-center justify-between gap-2 transition-all border shrink-0 ${
                      selected
                        ? "bg-[#FFF1EC] border-[#EA584D]/70 text-[#2B241D] shadow-xs"
                        : "bg-white/85 border-transparent hover:bg-white hover:border-[#E6DACB] text-[#3B322A]"
                    } ${disabled ? "opacity-60 cursor-not-allowed" : "cursor-pointer"}`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5 flex-wrap">
                        <span
                          className={`text-xs font-semibold truncate ${
                            selected ? "text-[#C93F35]" : "text-[#2B241D]"
                          }`}
                        >
                          {app.displayName}
                        </span>
                        {app.isPlaying && (
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-100 border border-emerald-300 px-1.5 py-0.2 text-[10px] font-medium text-emerald-800 shrink-0">
                            <Volume2 className="w-2.5 h-2.5" />
                            發聲中
                          </span>
                        )}
                        {!app.isPlaying && app.isMediaOrBrowser && (
                          <span className="rounded-full bg-orange-100 border border-orange-200 px-1.5 text-[10px] font-medium text-orange-800 shrink-0">
                            常用
                          </span>
                        )}
                      </div>
                      <div
                        className="text-[11px] text-[#7D6E60] truncate mt-0.5"
                        title={app.windowTitle}
                      >
                        {app.windowTitle}
                      </div>
                    </div>

                    {selected ? (
                      <span className="inline-flex items-center gap-0.5 text-[10px] font-semibold px-2 py-0.5 rounded-full bg-[#EA584D] text-white shrink-0">
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                        已選
                      </span>
                    ) : (
                      <span className="h-4 w-4 rounded-full border border-[#D8CBB9] bg-white/70 shrink-0" />
                    )}
                  </button>
                );
              })
            )}
          </div>
        </div>
      )}

      {/* Mode 2: Full System Audio Info */}
      {sourceMode === "system" && (
        <div className="flex-1 flex flex-col items-center justify-center rounded-xl bg-[#FAF6F0] border border-[#EAE0D3] px-4 py-3 text-center gap-1.5">
          <MonitorSpeaker className="w-6 h-6 text-[#D89A72]" />
          <div className="text-xs font-semibold text-[#3B322A]">全系統聲音內錄</div>
          <div className="text-[11px] text-[#7D6E60] leading-relaxed">
            直接擷取電腦預設播放裝置的所有聲音，免設定立體聲混音或虛擬音效卡。
          </div>
        </div>
      )}

      {/* Mode 3: Pure Microphone Picker */}
      {sourceMode === "mic" && (
        <div className="flex flex-col gap-2 flex-1 min-h-0">
          <div className="flex items-center justify-between shrink-0">
            <span className="text-xs font-medium text-[#5C4F43]">選擇收音麥克風</span>
            <button
              type="button"
              disabled={disabled || loadingMics}
              onClick={onRefreshMics}
              className="flex items-center gap-1 rounded-lg bg-[#F5EDE3] hover:bg-[#EDE1D3] border border-[#E6DACB] px-2 py-1 text-[11px] font-medium text-[#5C4F43] transition-colors cursor-pointer disabled:opacity-40"
            >
              <RefreshCw className={`w-3 h-3 ${loadingMics ? "animate-spin" : ""}`} />
              重新整理
            </button>
          </div>

          <div className="flex-1 min-h-0 overflow-y-auto rounded-xl bg-[#FAF6F0] border border-[#EAE0D3] p-1.5 flex flex-col gap-1">
            {mics.length === 0 ? (
              <div className="h-full flex items-center justify-center text-xs text-[#8C7D6E]">
                偵測不到可用的麥克風裝置
              </div>
            ) : (
              mics.map((mic) => {
                const selected = mic.id === selectedMicId;
                return (
                  <button
                    key={mic.id}
                    type="button"
                    disabled={disabled}
                    onClick={() => onSelectMic(mic.id)}
                    className={`w-full text-left rounded-lg px-2.5 py-2 flex items-center justify-between gap-2 transition-all border shrink-0 ${
                      selected
                        ? "bg-[#FFF1EC] border-[#EA584D]/70 text-[#2B241D]"
                        : "bg-white/85 border-transparent hover:bg-white hover:border-[#E6DACB] text-[#3B322A]"
                    } ${disabled ? "opacity-60 cursor-not-allowed" : "cursor-pointer"}`}
                  >
                    <div className="min-w-0 flex-1 flex items-center gap-1.5">
                      <Mic
                        className={`w-3.5 h-3.5 shrink-0 ${
                          selected ? "text-[#EA584D]" : "text-[#9A8B7C]"
                        }`}
                      />
                      <span className="text-xs font-semibold truncate">{mic.name}</span>
                      {mic.isDefault && (
                        <span className="rounded-full bg-orange-100 border border-orange-200 px-1.5 text-[10px] font-medium text-orange-800 shrink-0">
                          系統預設
                        </span>
                      )}
                    </div>
                    {selected ? (
                      <span className="inline-flex items-center gap-0.5 text-[10px] font-semibold px-2 py-0.5 rounded-full bg-[#EA584D] text-white shrink-0">
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                        已選
                      </span>
                    ) : (
                      <span className="h-4 w-4 rounded-full border border-[#D8CBB9] bg-white/70 shrink-0" />
                    )}
                  </button>
                );
              })
            )}
          </div>

          {/* Live Mic Gain & Mute Bar */}
          <div className="rounded-xl bg-[#FAF6F0] border border-[#EAE0D3] px-2.5 py-1.5 flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={onToggleMicMuted}
              className={`p-1 rounded-lg transition-colors cursor-pointer ${
                micMuted
                  ? "bg-rose-100 text-rose-700"
                  : "bg-white text-[#5C4F43] hover:text-[#EA584D] border border-[#E6DACB]"
              }`}
              title={micMuted ? "取消靜音" : "麥克風靜音"}
            >
              {micMuted ? <MicOff className="w-3.5 h-3.5" /> : <Mic className="w-3.5 h-3.5" />}
            </button>
            <span className="text-[11px] text-[#6E6053] shrink-0">收音音量</span>
            <input
              type="range"
              min={0.2}
              max={2.0}
              step={0.05}
              value={micGain}
              onChange={(e) => onChangeMicGain(Number(e.target.value))}
              className="sonara-slider flex-1"
            />
            <span className="text-[11px] font-mono font-semibold text-[#5C4F43] w-9 text-right">
              {micMuted ? "靜音" : `${gainPct}%`}
            </span>
          </div>
        </div>
      )}

      {/* Mix-in Microphone Bar (Available in Both App Mode & System Mode) */}
      {sourceMode !== "mic" && (
        <div className="rounded-xl bg-[#FDF9F3] border border-[#EAE0D3] px-2.5 py-2 flex flex-col gap-2 shrink-0">
          <div className="flex items-center justify-between gap-2">
            <label
              className={`flex items-center gap-2 text-xs font-semibold text-[#3B322A] ${
                disabled ? "opacity-60" : "cursor-pointer"
              }`}
            >
              <input
                type="checkbox"
                disabled={disabled}
                checked={includeMic}
                onChange={(e) => onToggleIncludeMic(e.target.checked)}
                className="h-3.5 w-3.5 accent-[#EA584D] rounded cursor-pointer"
              />
              <Mic className={`w-3.5 h-3.5 ${includeMic ? "text-[#EA584D]" : "text-[#9A8B7C]"}`} />
              <span>同時混錄麥克風</span>
            </label>

            {includeMic && (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={onToggleMicMuted}
                  className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold transition-colors cursor-pointer ${
                    micMuted
                      ? "bg-rose-100 text-rose-700 border border-rose-300"
                      : "bg-emerald-100 text-emerald-800 border border-emerald-300"
                  }`}
                  title="錄音中亦可隨時靜音或開啟麥克風"
                >
                  {micMuted ? <MicOff className="w-2.5 h-2.5" /> : <Mic className="w-2.5 h-2.5" />}
                  {micMuted ? "已靜音" : `${gainPct}%`}
                </button>
              </div>
            )}
          </div>

          {includeMic && (
            <div className="flex items-center gap-2">
              <select
                disabled={disabled || mics.length === 0}
                value={selectedMicId ?? ""}
                onChange={(e) => onSelectMic(e.target.value)}
                className="flex-1 min-w-0 rounded-lg bg-white border border-[#E2D6C6] px-2 py-1 text-[11px] text-[#2B241D] focus:outline-none focus:border-[#EA584D] disabled:opacity-60"
              >
                {mics.length === 0 ? (
                  <option value="">找不到可用麥克風</option>
                ) : (
                  mics.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.isDefault ? `${m.name} (預設)` : m.name}
                    </option>
                  ))
                )}
              </select>
              <input
                type="range"
                min={0.2}
                max={2.0}
                step={0.05}
                value={micGain}
                onChange={(e) => onChangeMicGain(Number(e.target.value))}
                className="sonara-slider w-20 shrink-0"
                title={`麥克風音量 ${gainPct}%`}
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
};
