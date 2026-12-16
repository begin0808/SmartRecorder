import React, { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Check, FolderOpen, Music, Pause, Pencil, Play, Trash2, X } from "lucide-react";
import { formatDuration, formatFileSize, type RecordingFileItem } from "../types";

interface RecordingsListProps {
  items: RecordingFileItem[];
  onRename: (oldPath: string, newStem: string) => Promise<void>;
  onDelete: (path: string) => Promise<void>;
  onReveal: (path: string) => Promise<void>;
}

export const RecordingsList: React.FC<RecordingsListProps> = ({
  items,
  onRename,
  onDelete,
  onReveal,
}) => {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playingPath, setPlayingPath] = useState<string | null>(null);
  const [isPaused, setIsPaused] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);

  const [editingPath, setEditingPath] = useState<string | null>(null);
  const [editValue, setEditValue] = useState("");
  const [confirmDeletePath, setConfirmDeletePath] = useState<string | null>(null);

  useEffect(() => {
    const audio = new Audio();
    audioRef.current = audio;

    const onTime = () => setCurrentTime(audio.currentTime);
    const onMeta = () => setDuration(audio.duration || 0);
    const onEnd = () => {
      setPlayingPath(null);
      setIsPaused(false);
      setCurrentTime(0);
    };

    audio.addEventListener("timeupdate", onTime);
    audio.addEventListener("loadedmetadata", onMeta);
    audio.addEventListener("ended", onEnd);
    return () => {
      audio.pause();
      audio.removeEventListener("timeupdate", onTime);
      audio.removeEventListener("loadedmetadata", onMeta);
      audio.removeEventListener("ended", onEnd);
    };
  }, []);

  const togglePlay = (item: RecordingFileItem) => {
    const audio = audioRef.current;
    if (!audio) return;

    if (playingPath === item.path) {
      if (isPaused) {
        audio.play().catch(() => {});
        setIsPaused(false);
      } else {
        audio.pause();
        setIsPaused(true);
      }
      return;
    }

    audio.src = convertFileSrc(item.path);
    audio.currentTime = 0;
    setCurrentTime(0);
    setDuration(0);
    setPlayingPath(item.path);
    setIsPaused(false);
    audio.play().catch(() => {});
  };

  const handleSeek = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = Number(e.target.value);
    if (audioRef.current) {
      audioRef.current.currentTime = val;
      setCurrentTime(val);
    }
  };

  const startEdit = (item: RecordingFileItem) => {
    const stem = item.fileName.replace(/\.[^.]+$/, "");
    setEditingPath(item.path);
    setEditValue(stem);
  };

  const commitEdit = async (oldPath: string) => {
    if (playingPath === oldPath && audioRef.current) {
      audioRef.current.pause();
      setPlayingPath(null);
    }
    try {
      await onRename(oldPath, editValue);
    } finally {
      setEditingPath(null);
    }
  };

  const handleDelete = async (path: string) => {
    if (confirmDeletePath !== path) {
      setConfirmDeletePath(path);
      return;
    }
    if (playingPath === path && audioRef.current) {
      audioRef.current.pause();
      setPlayingPath(null);
    }
    setConfirmDeletePath(null);
    await onDelete(path);
  };

  if (items.length === 0) {
    return (
      <div className="h-full rounded-2xl bg-white border border-[#EAE0D3] flex flex-col items-center justify-center p-6 text-center text-[#8C7D6E] gap-2">
        <Music className="w-8 h-8 text-[#D1C1AE]" />
        <div className="text-xs font-semibold text-[#5C4F43]">尚無錄音檔案</div>
        <div className="text-[11px] leading-relaxed">
          選擇音源並按下錄音，完成後將顯示於此處供即時試聽與改名
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-1.5">
      {items.map((item) => {
        const isCurrent = playingPath === item.path;
        const isEditing = editingPath === item.path;
        const isConfirmingDel = confirmDeletePath === item.path;

        return (
          <div
            key={item.path}
            className={`rounded-xl px-2.5 py-2 border transition-all flex flex-col gap-1.5 ${
              isCurrent
                ? "bg-[#FFF3EE] border-[#EA584D]/45 shadow-xs"
                : "bg-white border-[#EAE0D3] hover:border-[#D9C9B6]"
            }`}
          >
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => togglePlay(item)}
                className={`h-7 w-7 rounded-full flex items-center justify-center shrink-0 transition-colors cursor-pointer ${
                  isCurrent && !isPaused
                    ? "bg-[#EA584D] text-white shadow-sm"
                    : "bg-[#F5EDE3] hover:bg-[#EA584D] text-[#5C4F43] hover:text-white"
                }`}
                title={isCurrent && !isPaused ? "暫停" : "試聽"}
              >
                {isCurrent && !isPaused ? (
                  <Pause className="w-3.5 h-3.5" />
                ) : (
                  <Play className="w-3.5 h-3.5 translate-x-[0.5px]" />
                )}
              </button>

              <div className="min-w-0 flex-1">
                {isEditing ? (
                  <div className="flex items-center gap-1">
                    <input
                      autoFocus
                      value={editValue}
                      onChange={(e) => setEditValue(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") commitEdit(item.path);
                        if (e.key === "Escape") setEditingPath(null);
                      }}
                      className="w-full rounded bg-white border border-[#EA584D] px-2 py-0.5 text-xs text-[#2B241D] focus:outline-none"
                    />
                    <button
                      type="button"
                      onClick={() => commitEdit(item.path)}
                      className="p-1 text-emerald-600 hover:text-emerald-700 cursor-pointer"
                    >
                      <Check className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setEditingPath(null)}
                      className="p-1 text-[#8C7D6E] hover:text-[#2B241D] cursor-pointer"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                ) : (
                  <>
                    <div
                      className="text-xs font-semibold text-[#2B241D] truncate"
                      title={item.fileName}
                    >
                      {item.fileName}
                    </div>
                    <div className="flex items-center gap-2 text-[10px] text-[#7D6E60] mt-0.5">
                      <span className="uppercase px-1.5 py-0.2 rounded bg-[#F5EDE3] text-[#6E6053] font-mono font-medium">
                        {item.extension}
                      </span>
                      <span>{formatFileSize(item.sizeBytes)}</span>
                    </div>
                  </>
                )}
              </div>

              {!isEditing && (
                <div className="flex items-center gap-0.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => startEdit(item)}
                    className="p-1.5 rounded-lg text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F5EDE3] transition-colors cursor-pointer"
                    title="重新命名"
                  >
                    <Pencil className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onReveal(item.path)}
                    className="p-1.5 rounded-lg text-[#7D6E60] hover:text-[#2B241D] hover:bg-[#F5EDE3] transition-colors cursor-pointer"
                    title="在檔案總管中顯示"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => handleDelete(item.path)}
                    onBlur={() => setConfirmDeletePath(null)}
                    className={`p-1.5 rounded-lg transition-colors cursor-pointer ${
                      isConfirmingDel
                        ? "bg-[#EA584D] text-white"
                        : "text-[#7D6E60] hover:text-[#D6483E] hover:bg-[#FFF1EC]"
                    }`}
                    title={isConfirmingDel ? "再點一次確認刪除" : "刪除"}
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}
            </div>

            {isCurrent && (
              <div className="flex items-center gap-2 pl-9 pr-1">
                <span className="text-[10px] font-mono text-[#7D6E60] w-9">
                  {formatDuration(currentTime)}
                </span>
                <input
                  type="range"
                  min={0}
                  max={duration || 1}
                  step={0.1}
                  value={currentTime}
                  onChange={handleSeek}
                  className="sonara-slider flex-1"
                />
                <span className="text-[10px] font-mono text-[#7D6E60] w-9 text-right">
                  {formatDuration(duration)}
                </span>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
};
