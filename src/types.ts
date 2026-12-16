export type EnginePhase = "idle" | "waiting_for_audio" | "recording" | "paused";

export type OutputFormat = "mp3_192" | "mp3_320" | "wav";

export type SourceMode = "system" | "app" | "mic";

export interface MicDeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioAppInfo {
  pid: number;
  exeName: string;
  displayName: string;
  windowTitle: string;
  windowTitles: string[];
  isPlaying: boolean;
  hasAudioSession: boolean;
  isMediaOrBrowser: boolean;
}

export interface RecordingConfig {
  sourceMode: SourceMode;
  targetPid: number | null;
  targetAppName: string | null;
  includeMic: boolean;
  micDeviceId: string | null;
  micGain: number;
  micMuted: boolean;
  autoStopMins: number;
  autoSplitMins: number;
  format: OutputFormat;
  outputDir: string;
  filePrefix: string;
  autoStartOnAudio: boolean;
  autoSplitOnSilence: boolean;
  silenceThresholdDb: number;
  silenceDurationSecs: number;
}

export interface AudioTelemetry {
  phase: EnginePhase;
  rmsDb: number;
  peak: number;
  bars: number[];
  elapsedSecs: number;
  silenceCountdownSecs: number;
  timerRemainingSecs: number | null;
  nextSplitRemainingSecs: number | null;
  segmentIndex: number;
  savedCount: number;
}

export interface SavedSegmentEvent {
  path: string;
  fileName: string;
  durationSecs: number;
  sizeBytes: number;
  segmentIndex: number;
  reason: "auto_split" | "time_split" | "manual_split" | "timer_stop" | "stop";
}

export interface RecordingFileItem {
  path: string;
  fileName: string;
  sizeBytes: number;
  modifiedMs: number;
  extension: string;
}

export function formatDuration(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "00:00";
  const total = Math.floor(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) {
    return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
