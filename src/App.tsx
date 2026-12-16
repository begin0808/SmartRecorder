import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  AudioLines,
  Circle,
  Clock,
  ListMusic,
  Mic,
  MicOff,
  Minimize2,
  Minus,
  Pause,
  Pin,
  PinOff,
  Play,
  Scissors,
  Settings2,
  Square,
  X,
} from "lucide-react";

import { MiniBar } from "./components/MiniBar";
import { RecordingsList } from "./components/RecordingsList";
import { SmartSettings } from "./components/SmartSettings";
import { SourceSelector } from "./components/SourceSelector";
import { WaveformVisualizer } from "./components/WaveformVisualizer";
import {
  formatDuration,
  type AudioAppInfo,
  type AudioTelemetry,
  type MicDeviceInfo,
  type RecordingConfig,
  type RecordingFileItem,
  type SavedSegmentEvent,
} from "./types";

const STORAGE_KEY = "sonara_prefs_v1";

const DEFAULT_TELEMETRY: AudioTelemetry = {
  phase: "idle",
  rmsDb: -80,
  peak: 0,
  bars: new Array(32).fill(0),
  elapsedSecs: 0,
  silenceCountdownSecs: 0,
  timerRemainingSecs: null,
  nextSplitRemainingSecs: null,
  segmentIndex: 0,
  savedCount: 0,
};

interface ToastMessage {
  id: number;
  kind: "success" | "error" | "info";
  text: string;
}

export function App() {
  const [config, setConfig] = useState<RecordingConfig>(() => {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        return {
          sourceMode: parsed.sourceMode ?? "app",
          targetPid: null,
          targetAppName: null,
          includeMic: parsed.includeMic ?? false,
          micDeviceId: parsed.micDeviceId ?? null,
          micGain: parsed.micGain ?? 1.0,
          micMuted: false,
          autoStopMins: parsed.autoStopMins ?? 0,
          autoSplitMins: parsed.autoSplitMins ?? 0,
          format: parsed.format ?? "mp3_192",
          outputDir: parsed.outputDir ?? "",
          filePrefix: !parsed.filePrefix || parsed.filePrefix === "BAND" ? "錄音" : parsed.filePrefix,
          autoStartOnAudio: parsed.autoStartOnAudio ?? true,
          autoSplitOnSilence: parsed.autoSplitOnSilence ?? true,
          silenceThresholdDb: parsed.silenceThresholdDb ?? -45,
          silenceDurationSecs: parsed.silenceDurationSecs ?? 3.0,
        };
      }
    } catch {
      // ignore storage errors
    }
    return {
      sourceMode: "app",
      targetPid: null,
      targetAppName: null,
      includeMic: false,
      micDeviceId: null,
      micGain: 1.0,
      micMuted: false,
      autoStopMins: 0,
      autoSplitMins: 0,
      format: "mp3_192",
      outputDir: "",
      filePrefix: "錄音",
      autoStartOnAudio: true,
      autoSplitOnSilence: true,
      silenceThresholdDb: -45,
      silenceDurationSecs: 3.0,
    };
  });

  const [apps, setApps] = useState<AudioAppInfo[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [mics, setMics] = useState<MicDeviceInfo[]>([]);
  const [loadingMics, setLoadingMics] = useState(false);
  const [telemetry, setTelemetry] = useState<AudioTelemetry>(DEFAULT_TELEMETRY);
  const [recordings, setRecordings] = useState<RecordingFileItem[]>([]);
  const [activeTab, setActiveTab] = useState<"settings" | "clips">("clips");
  const [miniMode, setMiniMode] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [closeToTray, setCloseToTray] = useState<boolean>(() => {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) return JSON.parse(raw).closeToTray ?? true;
    } catch {
      // ignore
    }
    return true;
  });
  const [hotkeysEnabled, setHotkeysEnabled] = useState<boolean>(() => {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) return JSON.parse(raw).hotkeysEnabled ?? true;
    } catch {
      // ignore
    }
    return true;
  });
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [busy, setBusy] = useState(false);

  const showToast = useCallback((kind: ToastMessage["kind"], text: string) => {
    const id = Date.now();
    setToast({ id, kind, text });
    window.setTimeout(() => {
      setToast((curr) => (curr && curr.id === id ? null : curr));
    }, 3600);
  }, []);

  const refreshApps = useCallback(async () => {
    setLoadingApps(true);
    try {
      const list = await invoke<AudioAppInfo[]>("cmd_list_audio_apps");
      setApps(list);
      setConfig((prev) => {
        if (prev.targetPid && list.some((a) => a.pid === prev.targetPid)) {
          return prev;
        }
        // Prefer an app whose title/exe mentions BAND, otherwise first priority browser/playing app
        const band = list.find(
          (a) =>
            a.exeName.toLowerCase().includes("band") ||
            a.windowTitle.toLowerCase().includes("band")
        );
        const first = band ?? list[0] ?? null;
        return first
          ? { ...prev, targetPid: first.pid, targetAppName: first.displayName }
          : { ...prev, targetPid: null, targetAppName: null };
      });
    } catch (err) {
      showToast("error", `掃描應用程式失敗: ${String(err)}`);
    } finally {
      setLoadingApps(false);
    }
  }, [showToast]);

  const refreshMics = useCallback(async () => {
    setLoadingMics(true);
    try {
      const list = await invoke<MicDeviceInfo[]>("cmd_list_mic_devices");
      setMics(list);
      setConfig((prev) => {
        if (prev.micDeviceId && list.some((m) => m.id === prev.micDeviceId)) {
          return prev;
        }
        const def = list.find((m) => m.isDefault) ?? list[0] ?? null;
        return { ...prev, micDeviceId: def ? def.id : null };
      });
    } catch (err) {
      showToast("error", `掃描麥克風失敗: ${String(err)}`);
    } finally {
      setLoadingMics(false);
    }
  }, [showToast]);

  const refreshRecordings = useCallback(async (dir: string) => {
    if (!dir) return;
    try {
      const list = await invoke<RecordingFileItem[]>("cmd_list_recordings", { outputDir: dir });
      setRecordings(list);
    } catch {
      // ignore if folder not ready
    }
  }, []);

  useEffect(() => {
    (async () => {
      let dir = config.outputDir;
      if (!dir) {
        dir = await invoke<string>("cmd_get_default_output_dir");
        setConfig((prev) => ({ ...prev, outputDir: dir }));
      }
      await refreshRecordings(dir);
      await refreshApps();
      await refreshMics();
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({
          sourceMode: config.sourceMode,
          includeMic: config.includeMic,
          micDeviceId: config.micDeviceId,
          micGain: config.micGain,
          autoStopMins: config.autoStopMins,
          autoSplitMins: config.autoSplitMins,
          format: config.format,
          outputDir: config.outputDir,
          filePrefix: config.filePrefix,
          autoStartOnAudio: config.autoStartOnAudio,
          autoSplitOnSilence: config.autoSplitOnSilence,
          silenceThresholdDb: config.silenceThresholdDb,
          silenceDurationSecs: config.silenceDurationSecs,
          closeToTray,
          hotkeysEnabled,
        })
      );
    } catch {
      // ignore
    }
  }, [config, closeToTray, hotkeysEnabled]);

  // Sync tray & hotkey preferences to Rust backend
  useEffect(() => {
    invoke<string[]>("cmd_set_app_prefs", {
      closeToTray,
      hotkeysEnabled,
      outputDir: config.outputDir || null,
    }).catch(() => {});
  }, [closeToTray, hotkeysEnabled, config.outputDir]);

  useEffect(() => {
    const unlistenTelemetry = listen<AudioTelemetry>("audio-telemetry", (e) => {
      setTelemetry(e.payload);
    });
    const unlistenSaved = listen<SavedSegmentEvent>("segment-saved", (e) => {
      const ev = e.payload;
      const tag =
        ev.reason === "auto_split"
          ? "靜音自動分段已存檔"
          : ev.reason === "time_split"
            ? "定時自動切段已存檔（繼續錄製中）"
            : ev.reason === "manual_split"
              ? "手動切段已存檔"
              : ev.reason === "timer_stop"
                ? "定時到期已自動存檔"
                : "錄音已存檔";
      showToast("success", `${tag}：${ev.fileName} (${formatDuration(ev.durationSecs)})`);
      refreshRecordings(config.outputDir);
    });
    const unlistenTimer = listen("timer-auto-stopped", () => {
      setTelemetry(DEFAULT_TELEMETRY);
      showToast("info", "定時錄音時間已到，已自動停止並存檔");
      refreshRecordings(config.outputDir);
    });
    const unlistenErr = listen<string>("engine-error", (e) => {
      showToast("error", e.payload);
    });

    return () => {
      unlistenTelemetry.then((f) => f());
      unlistenSaved.then((f) => f());
      unlistenTimer.then((f) => f());
      unlistenErr.then((f) => f());
    };
  }, [config.outputDir, refreshRecordings, showToast]);

  const updateConfig = (patch: Partial<RecordingConfig>) => {
    setConfig((prev) => ({ ...prev, ...patch }));
  };

  const handleChangeMicGain = (gain: number) => {
    setConfig((prev) => {
      invoke("cmd_set_mic_live", { muted: prev.micMuted, gain }).catch(() => {});
      return { ...prev, micGain: gain };
    });
  };

  const handleToggleMicMuted = () => {
    setConfig((prev) => {
      const nextMuted = !prev.micMuted;
      invoke("cmd_set_mic_live", { muted: nextMuted, gain: prev.micGain }).catch(() => {});
      return { ...prev, micMuted: nextMuted };
    });
  };

  const handleSelectApp = (app: AudioAppInfo) => {
    setConfig((prev) => ({
      ...prev,
      targetPid: app.pid,
      targetAppName: app.displayName,
    }));
  };

  const handleStart = async () => {
    if (busy) return;
    if (config.sourceMode === "app" && !config.targetPid) {
      showToast("error", "請先選擇要錄製的應用程式");
      return;
    }
    if ((config.sourceMode === "mic" || config.includeMic) && mics.length === 0) {
      showToast("error", "找不到可用的麥克風裝置，請檢查麥克風連線");
      return;
    }
    setBusy(true);
    try {
      const snap = await invoke<{
        phase: AudioTelemetry["phase"];
        segmentIndex: number;
        savedCount: number;
      }>("cmd_start_recording", { config });
      setTelemetry((prev) => ({
        ...prev,
        phase: snap.phase,
        segmentIndex: snap.segmentIndex,
        savedCount: snap.savedCount,
        elapsedSecs: 0,
      }));
      showToast(
        "info",
        snap.phase === "waiting_for_audio"
          ? "進入待命聆聽：播放語音即自動起錄"
          : "開始錄製中"
      );
    } catch (err) {
      showToast("error", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await invoke("cmd_stop_recording");
      setTelemetry(DEFAULT_TELEMETRY);
      await refreshRecordings(config.outputDir);
    } catch (err) {
      showToast("error", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleTogglePause = async () => {
    try {
      if (telemetry.phase === "paused") {
        await invoke("cmd_resume_recording");
      } else {
        await invoke("cmd_pause_recording");
      }
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleManualSplit = async () => {
    try {
      await invoke("cmd_split_segment");
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleChooseFolder = async () => {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        defaultPath: config.outputDir || undefined,
        title: "選擇錄音存檔資料夾",
      });
      if (typeof selected === "string" && selected) {
        updateConfig({ outputDir: selected });
        await refreshRecordings(selected);
      }
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleOpenFolder = async () => {
    if (!config.outputDir) return;
    try {
      await invoke("cmd_open_folder", { dir: config.outputDir });
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleToggleMini = async () => {
    const next = !miniMode;
    try {
      await invoke("cmd_set_window_mode", { mini: next, alwaysOnTop });
      setMiniMode(next);
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleTogglePin = async () => {
    const next = !alwaysOnTop;
    try {
      await getCurrentWindow().setAlwaysOnTop(next);
      setAlwaysOnTop(next);
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleRename = async (oldPath: string, newStem: string) => {
    try {
      await invoke("cmd_rename_recording", { oldPath, newStem });
      await refreshRecordings(config.outputDir);
      showToast("success", "檔案已重新命名");
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleDelete = async (path: string) => {
    try {
      await invoke("cmd_delete_recording", { path });
      await refreshRecordings(config.outputDir);
      showToast("info", "已刪除錄音檔");
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const handleReveal = async (path: string) => {
    try {
      await invoke("cmd_reveal_in_explorer", { path });
    } catch (err) {
      showToast("error", String(err));
    }
  };

  const isActive = telemetry.phase !== "idle";
  const micActive = config.sourceMode === "mic" || config.includeMic;

  // Keep latest handlers in a ref so Global Hotkeys & Tray Menu never hit stale closures
  const actionsRef = useRef({
    isActive,
    handleStart,
    handleStop,
    handleTogglePause,
    handleManualSplit,
    handleToggleMicMuted,
    handleToggleMini,
  });
  actionsRef.current = {
    isActive,
    handleStart,
    handleStop,
    handleTogglePause,
    handleManualSplit,
    handleToggleMicMuted,
    handleToggleMini,
  };

  useEffect(() => {
    const unlistenHotkey = listen<string>("hotkey-action", (e) => {
      const a = actionsRef.current;
      switch (e.payload) {
        case "toggle_record":
          if (a.isActive) a.handleStop();
          else a.handleStart();
          break;
        case "toggle_pause":
          if (a.isActive) a.handleTogglePause();
          break;
        case "manual_split":
          if (a.isActive) a.handleManualSplit();
          break;
        case "toggle_mic_mute":
          a.handleToggleMicMuted();
          break;
        case "toggle_mini":
          a.handleToggleMini();
          break;
      }
    });
    return () => {
      unlistenHotkey.then((f) => f());
    };
  }, []);

  if (miniMode) {
    return (
      <MiniBar
        telemetry={telemetry}
        micActive={micActive}
        micMuted={config.micMuted}
        onToggleMicMuted={handleToggleMicMuted}
        onStart={handleStart}
        onStop={handleStop}
        onTogglePause={handleTogglePause}
        onManualSplit={handleManualSplit}
        onExpand={handleToggleMini}
      />
    );
  }

  const statusPill = {
    idle: {
      label: "待機中",
      cls: "bg-[#EFE6DA] text-[#6B5D50] border-[#E0D4C4]",
    },
    waiting_for_audio: {
      label: "待命聆聽",
      cls: "bg-amber-100 text-amber-800 border-amber-300",
    },
    recording: {
      label: "錄音中",
      cls: "bg-rose-100 text-rose-700 border-rose-300",
    },
    paused: {
      label: "已暫停",
      cls: "bg-sky-100 text-sky-800 border-sky-300",
    },
  }[telemetry.phase];

  return (
    <div className="relative h-full w-full rounded-2xl bg-gradient-to-b from-[#FDFBF7] to-[#F6EFE6] border border-[#E2D6C6] flex flex-col overflow-hidden shadow-2xl">
      {/* Subtle Warm Sunlight Glow */}
      <div
        className={`pointer-events-none absolute -top-24 left-1/2 -translate-x-1/2 h-52 w-80 rounded-full blur-3xl transition-colors duration-500 ${
          telemetry.phase === "recording"
            ? "bg-rose-300/35"
            : telemetry.phase === "waiting_for_audio"
              ? "bg-amber-200/45"
              : "bg-orange-200/35"
        }`}
      />

      {/* Custom Frameless Titlebar */}
      <header
        data-tauri-drag-region
        className="relative z-10 flex items-center justify-between px-4 py-2.5 bg-white/75 backdrop-blur-md border-b border-[#EAE0D3] shrink-0"
      >
        <div data-tauri-drag-region className="flex items-center gap-2">
          <div className="h-6 w-6 rounded-lg bg-gradient-to-br from-[#EA584D] to-[#F59E0B] flex items-center justify-center shadow-sm">
            <AudioLines className="w-3.5 h-3.5 text-white" />
          </div>
          <span className="text-sm font-bold tracking-wide text-[#2B241D]">
            Studio0808 智慧錄音機
          </span>
          <span className="text-[10px] font-mono text-[#9A8B7C]">v1.0.0</span>
          <span
            className={`text-[10px] font-semibold px-2 py-0.5 rounded-full border ${statusPill.cls}`}
          >
            {statusPill.label}
          </span>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={handleTogglePin}
            className={`p-1.5 rounded-lg transition-colors cursor-pointer ${
              alwaysOnTop
                ? "bg-[#FFF0EB] text-[#EA584D]"
                : "text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F2E9DE]"
            }`}
            title={alwaysOnTop ? "取消視窗置頂" : "視窗置頂"}
          >
            {alwaysOnTop ? <Pin className="w-3.5 h-3.5" /> : <PinOff className="w-3.5 h-3.5" />}
          </button>
          <button
            type="button"
            onClick={handleToggleMini}
            className="p-1.5 rounded-lg text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F2E9DE] transition-colors cursor-pointer"
            title="切換迷你懸浮條模式"
          >
            <Minimize2 className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => getCurrentWindow().minimize()}
            className="p-1.5 rounded-lg text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F2E9DE] transition-colors cursor-pointer"
            title="最小化"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => getCurrentWindow().close()}
            className="p-1.5 rounded-lg text-[#7D6E60] hover:text-white hover:bg-[#EA584D] transition-colors cursor-pointer"
            title={closeToTray ? "縮小至系統匣常駐" : "關閉"}
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      {/* Main Wide Two-Column Content (No Outer Scroll Needed) */}
      <main className="relative z-10 flex-1 min-h-0 overflow-hidden p-3.5 grid grid-cols-12 gap-3.5">
        {/* Left Column: Audio Source + Live Visualizer & Controls */}
        <div className="col-span-6 flex flex-col gap-3 min-h-0">
          <SourceSelector
            sourceMode={config.sourceMode}
            onChangeMode={(mode) => updateConfig({ sourceMode: mode })}
            apps={apps}
            selectedPid={config.targetPid}
            onSelectApp={handleSelectApp}
            onRefreshApps={refreshApps}
            loadingApps={loadingApps}
            mics={mics}
            includeMic={config.includeMic}
            onToggleIncludeMic={(val) => updateConfig({ includeMic: val })}
            selectedMicId={config.micDeviceId}
            onSelectMic={(id) => updateConfig({ micDeviceId: id })}
            micGain={config.micGain}
            onChangeMicGain={handleChangeMicGain}
            micMuted={config.micMuted}
            onToggleMicMuted={handleToggleMicMuted}
            onRefreshMics={refreshMics}
            loadingMics={loadingMics}
            disabled={isActive}
          />

          {/* Visualizer + Transport Card */}
          <section className="rounded-2xl bg-white border border-[#EAE0D3] p-3 shadow-[0_2px_10px_rgba(120,85,50,0.05)] flex flex-col gap-2.5 shrink-0">
            <WaveformVisualizer
              bars={telemetry.bars}
              rmsDb={telemetry.rmsDb}
              thresholdDb={config.silenceThresholdDb}
              phase={telemetry.phase}
              silenceCountdownSecs={telemetry.silenceCountdownSecs}
              autoSplitEnabled={config.autoSplitOnSilence}
            />

            {/* Timer & Segment Info */}
            <div className="flex items-center justify-between px-1">
              <div className="flex items-baseline gap-2 flex-wrap">
                <span className="font-mono text-2xl font-bold tracking-tight text-[#2B241D] tabular-nums">
                  {formatDuration(telemetry.elapsedSecs)}
                </span>
                {isActive && (
                  <span className="text-[11px] font-semibold text-[#C93F35] bg-[#FFF0EB] border border-[#F5C5B8] px-2 py-0.5 rounded-full">
                    第 {telemetry.segmentIndex} 段
                  </span>
                )}
                {isActive && telemetry.timerRemainingSecs != null && (
                  <span className="inline-flex items-center gap-1 text-[11px] font-mono font-semibold text-amber-800 bg-amber-100 border border-amber-300 px-2 py-0.5 rounded-full">
                    <Clock className="w-3 h-3" />
                    剩餘 {formatDuration(telemetry.timerRemainingSecs)}
                  </span>
                )}
                {isActive && telemetry.nextSplitRemainingSecs != null && (
                  <span className="inline-flex items-center gap-1 text-[10px] font-mono font-semibold text-emerald-800 bg-emerald-100 border border-emerald-300 px-2 py-0.5 rounded-full">
                    切段 {formatDuration(telemetry.nextSplitRemainingSecs)}
                  </span>
                )}
                {!isActive && config.autoSplitMins > 0 && (
                  <span className="inline-flex items-center gap-1 text-[10px] font-medium text-emerald-700 bg-emerald-50 border border-emerald-200 px-2 py-0.5 rounded-full">
                    每 {config.autoSplitMins} 分切段
                  </span>
                )}
                {!isActive && config.autoStopMins > 0 && (
                  <span className="inline-flex items-center gap-1 text-[10px] font-medium text-amber-700 bg-amber-50 border border-amber-200 px-2 py-0.5 rounded-full">
                    <Clock className="w-2.5 h-2.5" />
                    定時 {config.autoStopMins} 分
                  </span>
                )}
              </div>

              <div className="text-[11px] text-[#7D6E60] flex items-center gap-2">
                <span className="uppercase font-mono font-semibold px-2 py-0.5 rounded-md bg-[#F5EDE3] text-[#5C4F43]">
                  {config.format === "wav"
                    ? "WAV"
                    : config.format === "mp3_320"
                      ? "MP3 320k"
                      : "MP3 192k"}
                </span>
                {isActive && telemetry.savedCount > 0 && (
                  <span className="text-emerald-700 font-semibold">
                    已存 {telemetry.savedCount} 檔
                  </span>
                )}
              </div>
            </div>

            {/* Transport Controls */}
            <div className="flex items-center justify-center gap-2 pt-0.5">
              {!isActive ? (
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleStart}
                  className="flex-1 h-10 rounded-xl bg-gradient-to-r from-[#EA584D] via-[#EF6D4C] to-[#F59042] hover:brightness-105 active:scale-[0.99] text-white font-semibold text-sm flex items-center justify-center gap-2 shadow-md shadow-orange-500/20 transition-all cursor-pointer disabled:opacity-50"
                >
                  <Circle className="w-3.5 h-3.5 fill-current" />
                  {config.autoStartOnAudio ? "開始待命錄音（偵測聲音起錄）" : "立即開始錄音"}
                </button>
              ) : (
                <>
                  {micActive && (
                    <button
                      type="button"
                      onClick={handleToggleMicMuted}
                      className={`h-10 w-10 rounded-xl border flex items-center justify-center transition-colors cursor-pointer shrink-0 ${
                        config.micMuted
                          ? "bg-rose-100 border-rose-300 text-rose-700"
                          : "bg-[#F5EDE3] hover:bg-[#EAE0D3] border-[#E2D5C4] text-[#3B322A]"
                      }`}
                      title={config.micMuted ? "取消麥克風靜音" : "麥克風靜音"}
                    >
                      {config.micMuted ? (
                        <MicOff className="w-4 h-4" />
                      ) : (
                        <Mic className="w-4 h-4" />
                      )}
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={handleTogglePause}
                    className="h-10 px-3.5 rounded-xl bg-[#F5EDE3] hover:bg-[#EAE0D3] border border-[#E2D5C4] text-[#3B322A] text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                  >
                    {telemetry.phase === "paused" ? (
                      <>
                        <Play className="w-3.5 h-3.5" />
                        繼續
                      </>
                    ) : (
                      <>
                        <Pause className="w-3.5 h-3.5" />
                        暫停
                      </>
                    )}
                  </button>

                  <button
                    type="button"
                    onClick={handleManualSplit}
                    className="h-10 px-3.5 rounded-xl bg-amber-100 hover:bg-amber-200 border border-amber-300 text-amber-900 text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                    title="立刻將目前錄音存檔，並無縫開始下一段"
                  >
                    <Scissors className="w-3.5 h-3.5" />
                    切段
                  </button>

                  <button
                    type="button"
                    disabled={busy}
                    onClick={handleStop}
                    className={`flex-1 h-10 rounded-xl bg-[#EA584D] hover:bg-[#D94A3F] text-white text-sm font-semibold flex items-center justify-center gap-2 transition-all cursor-pointer shadow-sm ${
                      telemetry.phase === "recording" ? "animate-rec-pulse" : ""
                    }`}
                  >
                    <Square className="w-3.5 h-3.5 fill-current" />
                    停止並存檔
                  </button>
                </>
              )}
            </div>
          </section>
        </div>

        {/* Right Column: Recordings List & Smart Settings */}
        <div className="col-span-6 flex flex-col gap-2.5 min-h-0">
          <div className="grid grid-cols-2 gap-1 rounded-xl bg-[#EFE6DA] p-1 border border-[#E2D6C6] shrink-0">
            <button
              type="button"
              onClick={() => setActiveTab("clips")}
              className={`flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-semibold transition-all cursor-pointer ${
                activeTab === "clips"
                  ? "bg-white text-[#2B241D] shadow-xs"
                  : "text-[#6E6053] hover:text-[#2B241D]"
              }`}
            >
              <ListMusic className="w-3.5 h-3.5" />
              錄音清單 ({recordings.length})
            </button>
            <button
              type="button"
              onClick={() => setActiveTab("settings")}
              className={`flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-semibold transition-all cursor-pointer ${
                activeTab === "settings"
                  ? "bg-white text-[#2B241D] shadow-xs"
                  : "text-[#6E6053] hover:text-[#2B241D]"
              }`}
            >
              <Settings2 className="w-3.5 h-3.5" />
              智慧分段與輸出設定
            </button>
          </div>

          <div className="flex-1 min-h-0 overflow-y-auto pr-0.5">
            {activeTab === "clips" ? (
              <RecordingsList
                items={recordings}
                onRename={handleRename}
                onDelete={handleDelete}
                onReveal={handleReveal}
              />
            ) : (
              <SmartSettings
                config={config}
                onChange={updateConfig}
                closeToTray={closeToTray}
                onChangeCloseToTray={setCloseToTray}
                hotkeysEnabled={hotkeysEnabled}
                onChangeHotkeysEnabled={setHotkeysEnabled}
                onChooseFolder={handleChooseFolder}
                onOpenFolder={handleOpenFolder}
                disabled={isActive}
              />
            )}
          </div>
        </div>
      </main>

      {/* Floating Toast */}
      {toast && (
        <div className="pointer-events-none fixed bottom-3 left-4 right-4 z-50 flex justify-center">
          <div
            className={`rounded-xl px-3.5 py-2 text-xs font-semibold shadow-lg border max-w-full truncate ${
              toast.kind === "success"
                ? "bg-emerald-50 border-emerald-300 text-emerald-900"
                : toast.kind === "error"
                  ? "bg-rose-50 border-rose-300 text-rose-900"
                  : "bg-[#FFF8F0] border-[#E2D2BF] text-[#3B322A]"
            }`}
          >
            {toast.text}
          </div>
        </div>
      )}
    </div>
  );
}

export default App;
