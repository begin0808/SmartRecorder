import React from "react";
import { Clock, FolderOpen, HardDrive, Keyboard, Repeat, Sliders, Sparkles } from "lucide-react";
import type { OutputFormat, RecordingConfig } from "../types";

interface SmartSettingsProps {
  config: RecordingConfig;
  onChange: (patch: Partial<RecordingConfig>) => void;
  closeToTray: boolean;
  onChangeCloseToTray: (val: boolean) => void;
  hotkeysEnabled: boolean;
  onChangeHotkeysEnabled: (val: boolean) => void;
  onChooseFolder: () => void;
  onOpenFolder: () => void;
  disabled: boolean;
}

const FORMAT_OPTIONS: { value: OutputFormat; label: string; sub: string }[] = [
  { value: "mp3_192", label: "MP3", sub: "192k 推薦" },
  { value: "mp3_320", label: "MP3 HQ", sub: "320k 高音質" },
  { value: "wav", label: "WAV", sub: "無損原音" },
];

const TIMER_PRESETS = [
  { mins: 0, label: "不限時" },
  { mins: 30, label: "30分" },
  { mins: 60, label: "60分" },
  { mins: 120, label: "120分" },
  { mins: 180, label: "180分" },
];

const SPLIT_PRESETS = [
  { mins: 0, label: "關閉" },
  { mins: 15, label: "15分" },
  { mins: 30, label: "30分" },
  { mins: 60, label: "60分" },
];

export const SmartSettings: React.FC<SmartSettingsProps> = ({
  config,
  onChange,
  closeToTray,
  onChangeCloseToTray,
  hotkeysEnabled,
  onChangeHotkeysEnabled,
  onChooseFolder,
  onOpenFolder,
  disabled,
}) => {
  return (
    <div className="rounded-2xl bg-white border border-[#EAE0D3] p-3 shadow-[0_2px_10px_rgba(120,85,50,0.05)] flex flex-col gap-3">
      {/* Section 1: Smart Silence Automation */}
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center gap-1.5 text-xs font-semibold text-[#2B241D]">
          <Sparkles className="w-3.5 h-3.5 text-amber-500" />
          智慧語音分段
        </div>

        <label
          className={`flex items-center justify-between gap-2 rounded-xl bg-[#FAF6F0] px-2.5 py-1.5 border border-[#EAE0D3] ${
            disabled ? "opacity-55" : "cursor-pointer hover:border-[#DECDB9]"
          }`}
        >
          <div>
            <div className="text-xs text-[#2B241D] font-medium">有聲音才自動起錄</div>
            <div className="text-[10px] text-[#7D6E60]">
              含 0.35 秒預錄緩衝，按下播放不漏第一個字
            </div>
          </div>
          <input
            type="checkbox"
            disabled={disabled}
            checked={config.autoStartOnAudio}
            onChange={(e) => onChange({ autoStartOnAudio: e.target.checked })}
            className="h-4 w-4 accent-[#EA584D] rounded cursor-pointer"
          />
        </label>

        <label
          className={`flex items-center justify-between gap-2 rounded-xl bg-[#FAF6F0] px-2.5 py-1.5 border border-[#EAE0D3] ${
            disabled ? "opacity-55" : "cursor-pointer hover:border-[#DECDB9]"
          }`}
        >
          <div>
            <div className="text-xs text-[#2B241D] font-medium">靜音自動分段存檔</div>
            <div className="text-[10px] text-[#7D6E60]">
              播完一段自動去尾靜音存檔，並自動待命下一段
            </div>
          </div>
          <input
            type="checkbox"
            disabled={disabled}
            checked={config.autoSplitOnSilence}
            onChange={(e) => onChange({ autoSplitOnSilence: e.target.checked })}
            className="h-4 w-4 accent-[#EA584D] rounded cursor-pointer"
          />
        </label>

        {(config.autoStartOnAudio || config.autoSplitOnSilence) && (
          <div className="grid grid-cols-2 gap-3 rounded-xl bg-[#FDF9F3] px-2.5 py-2 border border-[#EFE5D8]">
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[11px]">
                <span className="text-[#6E6053]">靜音門檻</span>
                <span className="font-mono font-semibold text-amber-700">
                  {config.silenceThresholdDb} dB
                </span>
              </div>
              <input
                type="range"
                min={-60}
                max={-20}
                step={1}
                disabled={disabled}
                value={config.silenceThresholdDb}
                onChange={(e) => onChange({ silenceThresholdDb: Number(e.target.value) })}
                className="sonara-slider w-full"
              />
            </div>

            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-[11px]">
                <span className="text-[#6E6053]">靜音切段秒數</span>
                <span className="font-mono font-semibold text-[#D6483E]">
                  {config.silenceDurationSecs.toFixed(1)} 秒
                </span>
              </div>
              <input
                type="range"
                min={1.0}
                max={8.0}
                step={0.5}
                disabled={disabled || !config.autoSplitOnSilence}
                value={config.silenceDurationSecs}
                onChange={(e) => onChange({ silenceDurationSecs: Number(e.target.value) })}
                className="sonara-slider w-full"
              />
            </div>
          </div>
        )}
      </div>

      {/* Section 2: Long-Meeting Timer & Auto-Split-Continue */}
      <div className="flex flex-col gap-2 pt-2 border-t border-[#EFE5D8]">
        {/* Auto-Split & Continue (for multi-hour meetings) */}
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 text-xs font-semibold text-[#2B241D]">
              <Repeat className="w-3.5 h-3.5 text-emerald-600" />
              自動定時切段續錄
            </div>
            {config.autoSplitMins === 0 ? (
              <span className="text-[11px] font-medium text-[#8C7D6E] bg-[#F5EDE3] px-2 py-0.5 rounded-full">
                已關閉
              </span>
            ) : (
              <div className="flex items-center gap-1">
                <span className="text-[11px] text-[#5C4F43]">每</span>
                <input
                  type="number"
                  min={1}
                  max={360}
                  disabled={disabled}
                  value={config.autoSplitMins}
                  onChange={(e) =>
                    onChange({
                      autoSplitMins: Math.max(0, Math.min(360, Number(e.target.value) || 0)),
                    })
                  }
                  className="w-12 rounded-md bg-emerald-50 border border-emerald-300 px-1.5 py-0.5 text-center font-mono text-[11px] font-semibold text-emerald-900 focus:outline-none focus:border-emerald-500"
                />
                <span className="text-[11px] text-[#5C4F43]">分鐘切段續錄</span>
              </div>
            )}
          </div>
          <div className="grid grid-cols-4 gap-1">
            {SPLIT_PRESETS.map((p) => {
              const active = config.autoSplitMins === p.mins;
              return (
                <button
                  key={p.mins}
                  type="button"
                  disabled={disabled}
                  onClick={() => onChange({ autoSplitMins: p.mins })}
                  className={`rounded-lg py-1 text-[11px] font-semibold border transition-all ${
                    active
                      ? "bg-emerald-50 border-emerald-400 text-emerald-800"
                      : "bg-[#FAF6F0] border-[#EAE0D3] text-[#6E6053] hover:text-[#2B241D]"
                  } ${disabled ? "opacity-55 cursor-not-allowed" : "cursor-pointer"}`}
                >
                  {p.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* Auto-Stop Countdown Timer */}
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 text-xs font-semibold text-[#2B241D]">
              <Clock className="w-3.5 h-3.5 text-amber-600" />
              定時自動停止
            </div>
            {config.autoStopMins === 0 ? (
              <span className="text-[11px] font-medium text-[#8C7D6E] bg-[#F5EDE3] px-2 py-0.5 rounded-full">
                不限時（手動停止）
              </span>
            ) : (
              <div className="flex items-center gap-1">
                <span className="text-[11px] text-[#5C4F43]">錄滿</span>
                <input
                  type="number"
                  min={1}
                  max={600}
                  disabled={disabled}
                  value={config.autoStopMins}
                  onChange={(e) =>
                    onChange({
                      autoStopMins: Math.max(0, Math.min(600, Number(e.target.value) || 0)),
                    })
                  }
                  className="w-12 rounded-md bg-[#FFF1EC] border border-[#EA584D]/60 px-1.5 py-0.5 text-center font-mono text-[11px] font-semibold text-[#C93F35] focus:outline-none focus:border-[#EA584D]"
                />
                <span className="text-[11px] text-[#5C4F43]">分鐘停止</span>
              </div>
            )}
          </div>

          <div className="grid grid-cols-5 gap-1">
            {TIMER_PRESETS.map((p) => {
              const active = config.autoStopMins === p.mins;
              return (
                <button
                  key={p.mins}
                  type="button"
                  disabled={disabled}
                  onClick={() => onChange({ autoStopMins: p.mins })}
                  className={`rounded-lg py-1 text-[11px] font-semibold border transition-all ${
                    active
                      ? "bg-[#FFF1EC] border-[#EA584D]/70 text-[#C93F35]"
                      : "bg-[#FAF6F0] border-[#EAE0D3] text-[#6E6053] hover:text-[#2B241D]"
                  } ${disabled ? "opacity-55 cursor-not-allowed" : "cursor-pointer"}`}
                >
                  {p.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex items-center gap-1.5 rounded-lg bg-emerald-50/70 border border-emerald-200/70 px-2.5 py-1 text-[10px] text-emerald-800">
          <HardDrive className="w-3 h-3 shrink-0" />
          <span>已啟用即時串流寫入硬碟（超低記憶體、長會議防斷電遺失）</span>
        </div>
      </div>

      {/* Section 3: Format & Output Path */}
      <div className="flex flex-col gap-1.5 pt-2 border-t border-[#EFE5D8]">
        <div className="flex items-center gap-1.5 text-xs font-semibold text-[#2B241D]">
          <Sliders className="w-3.5 h-3.5 text-[#EA584D]" />
          輸出格式與存檔位置
        </div>

        <div className="grid grid-cols-3 gap-1.5">
          {FORMAT_OPTIONS.map((opt) => {
            const active = config.format === opt.value;
            return (
              <button
                key={opt.value}
                type="button"
                disabled={disabled}
                onClick={() => onChange({ format: opt.value })}
                className={`rounded-xl py-1 px-2 border text-center transition-all ${
                  active
                    ? "bg-[#FFF1EC] border-[#EA584D]/70 text-[#C93F35]"
                    : "bg-[#FAF6F0] border-[#EAE0D3] text-[#6E6053] hover:text-[#2B241D]"
                } ${disabled ? "opacity-55 cursor-not-allowed" : "cursor-pointer"}`}
              >
                <div className="text-xs font-semibold">{opt.label}</div>
                <div className="text-[10px] opacity-80">{opt.sub}</div>
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-5 gap-1.5 pt-0.5">
          <div className="col-span-2 flex flex-col gap-0.5">
            <span className="text-[10px] font-medium text-[#7D6E60] pl-0.5">檔名前綴</span>
            <input
              type="text"
              disabled={disabled}
              value={config.filePrefix}
              onChange={(e) => onChange({ filePrefix: e.target.value })}
              placeholder="例如：錄音、會議"
              className="w-full rounded-lg bg-[#FAF6F0] border border-[#E6DACB] px-2 py-1 text-xs text-[#2B241D] placeholder:text-[#A39485] focus:outline-none focus:border-[#EA584D]"
            />
          </div>
          <div className="col-span-3 flex flex-col gap-0.5">
            <span className="text-[10px] font-medium text-[#7D6E60] pl-0.5">存檔資料夾</span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                disabled={disabled}
                onClick={onChooseFolder}
                className="flex-1 truncate text-left rounded-lg bg-[#FAF6F0] border border-[#E6DACB] px-2 py-1 text-[11px] text-[#5C4F43] hover:border-[#D4C3AE] transition-colors cursor-pointer disabled:opacity-55"
                title={config.outputDir}
              >
                {config.outputDir || "選擇資料夾..."}
              </button>
              <button
                type="button"
                onClick={onOpenFolder}
                className="p-1.5 rounded-lg bg-[#F5EDE3] hover:bg-[#EDE1D3] border border-[#E6DACB] text-[#5C4F43] transition-colors cursor-pointer"
                title="開啟輸出資料夾"
              >
                <FolderOpen className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Section 4: Global Hotkeys & System Tray */}
      <div className="flex flex-col gap-1.5 pt-2 border-t border-[#EFE5D8]">
        <div className="flex items-center gap-1.5 text-xs font-semibold text-[#2B241D]">
          <Keyboard className="w-3.5 h-3.5 text-[#EA584D]" />
          全域快捷鍵與系統匣常駐
        </div>

        <label className="flex items-center justify-between gap-2 rounded-xl bg-[#FAF6F0] px-2.5 py-1.5 border border-[#EAE0D3] cursor-pointer hover:border-[#DECDB9]">
          <span className="text-xs text-[#2B241D] font-medium">啟用全域快捷鍵（背景可用）</span>
          <input
            type="checkbox"
            checked={hotkeysEnabled}
            onChange={(e) => onChangeHotkeysEnabled(e.target.checked)}
            className="h-4 w-4 accent-[#EA584D] rounded cursor-pointer"
          />
        </label>

        {hotkeysEnabled && (
          <div className="grid grid-cols-2 gap-1 rounded-xl bg-[#FDF9F3] border border-[#EFE5D8] p-2 text-[10px] text-[#6E6053]">
            <div className="flex items-center justify-between gap-1">
              <span>開始 / 停止</span>
              <kbd className="font-mono bg-white border border-[#E2D6C6] px-1.5 py-0.5 rounded text-[#2B241D]">
                Ctrl+Shift+R
              </kbd>
            </div>
            <div className="flex items-center justify-between gap-1">
              <span>暫停 / 繼續</span>
              <kbd className="font-mono bg-white border border-[#E2D6C6] px-1.5 py-0.5 rounded text-[#2B241D]">
                Ctrl+Shift+P
              </kbd>
            </div>
            <div className="flex items-center justify-between gap-1">
              <span>立即切段</span>
              <kbd className="font-mono bg-white border border-[#E2D6C6] px-1.5 py-0.5 rounded text-[#2B241D]">
                Ctrl+Shift+S
              </kbd>
            </div>
            <div className="flex items-center justify-between gap-1">
              <span>麥克風靜音</span>
              <kbd className="font-mono bg-white border border-[#E2D6C6] px-1.5 py-0.5 rounded text-[#2B241D]">
                Ctrl+Shift+M
              </kbd>
            </div>
          </div>
        )}

        <label className="flex items-center justify-between gap-2 rounded-xl bg-[#FAF6F0] px-2.5 py-1.5 border border-[#EAE0D3] cursor-pointer hover:border-[#DECDB9]">
          <div>
            <div className="text-xs text-[#2B241D] font-medium">按關閉時縮進系統匣常駐</div>
            <div className="text-[10px] text-[#7D6E60]">
              避免誤關中斷錄音；於右下角圖示按右鍵可結束程式
            </div>
          </div>
          <input
            type="checkbox"
            checked={closeToTray}
            onChange={(e) => onChangeCloseToTray(e.target.checked)}
            className="h-4 w-4 accent-[#EA584D] rounded cursor-pointer"
          />
        </label>
      </div>
    </div>
  );
};
