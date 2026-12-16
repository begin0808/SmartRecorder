# Studio0808 智慧錄音機

[![Release](https://img.shields.io/github/v/release/begin0808/SmartRecorder?color=ea584d&label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC)](https://github.com/begin0808/SmartRecorder/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(64--bit)-f59e0b)](#系統需求)
[![Built With](https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Rust%20%2B%20React-10b981)](#技術架構)
[![License](https://img.shields.io/badge/License-MIT-blue)](LICENSE)

> 輕量（僅約 5 MB）、高顏值暖色系、100% 離線運作的 **Windows 系統聲音、指定單一 App 與麥克風智慧錄製工具**。  
> *A lightweight, warm-themed Windows system, per-app & microphone smart audio recorder built with Tauri v2, Rust, and React.*

---

## 快速下載（免安裝綠色版）

一般使用者無需安裝開發環境、免裝 FFmpeg、免虛擬音效卡：

1. 前往 [**Releases 最新版本頁面**](https://github.com/begin0808/SmartRecorder/releases/latest) 下載 `Studio0808_SmartRecorder_v1.0.0_Windows_x64.zip`。
2. 完整解壓縮後，雙擊資料夾內的 **`Studio0808 智慧錄音機.exe`** 即可直接使用。
3. （選配）雙擊 **`建立桌面捷徑.bat`** 可一鍵在桌面建立啟動捷徑。

> **小提醒**：搬移至其他資料夾或隨身碟時，請將 `Studio0808 智慧錄音機.exe` 與同目錄的 `WebView2Loader.dll` 一起複製。

---

## 核心特色

- **5 種彈性錄音模式（免開立體聲混音、免裝虛擬音效卡）**
  - **指定單一 App 內錄**：利用 Windows 10/11 原生 WASAPI 程序樹內錄（Process Loopback），只錄選定軟體（如 Chrome、BAND、LINE、Zoom），自動過濾系統通知音與其他背景雜音。
  - **全系統聲音內錄**：直接擷取電腦預設播放裝置的所有聲音（WASAPI Loopback）。
  - **純麥克風錄音**：自動列出所有可用麥克風、支援即時音量增益（20%～200%）與一鍵靜音。
  - **指定 App ＋ 麥克風混錄** / **全系統 ＋ 麥克風混錄**：自動對齊取樣率並內建柔化防爆音限幅器（Soft-Knee Limiter），適合雙向通話、線上會議與教學解說。
- **專為多段語音設計的智慧靜音偵測**
  - **有聲音才自動起錄**：內建 0.35 秒預錄緩衝（Pre-roll），偵測到聲音瞬間自動起錄，不漏第一個字。
  - **靜音自動分段存檔**：連續靜音超過設定秒數後自動裁切多餘尾端空白、存成獨立檔案並自動待命下一段。
- **專為長會議設計的串流寫入與定時切段**
  - **即時串流寫入硬碟**：邊錄邊編碼並每 2 秒自動同步至磁碟，連錄數小時記憶體佔用仍低於 5 MB，意外斷電亦能保留已錄內容。
  - **自動定時切段續錄**：可設定每 15 / 30 / 60 分鐘自動存成獨立 MP3 並無縫續錄下一段。
  - **定時自動停止**：倒數歸零後自動完成編碼存檔並停止。
- **內建 MP3 / WAV 編碼器**：整合 LAME MP3 編碼器，無需另外安裝 FFmpeg，支援 MP3（192k / 320k）與無損 WAV。
- **高顏值暖色雙欄介面與便利操作**：60fps 即時聲波與 dB 門檻尺、迷你置頂懸浮條、全域快捷鍵、系統匣常駐、內建試聽與重新命名。

---

## 全域快捷鍵（背景／系統匣皆可用）

| 快捷鍵 | 功能 |
| :--- | :--- |
| `Ctrl + Shift + R` | 開始 / 停止錄音 |
| `Ctrl + Shift + P` | 暫停 / 繼續錄音 |
| `Ctrl + Shift + S` | 立即切段存檔 |
| `Ctrl + Shift + M` | 麥克風即時靜音切換 |

---

## 系統需求

- **作業系統**：Windows 10（Build 20348+）或 Windows 11（64-bit）
- **執行環境**：Windows 內建 Microsoft Edge WebView2 Runtime（Windows 11 預設已內建）
- **隱私聲明**：本軟體完全於本機離線運作，不連網、不收集任何使用者資料或音訊內容。

---

## 從原始碼建置（開發者指南）

### 環境需求
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://www.rust-lang.org/)（支援 `x86_64-pc-windows-msvc` 或 `x86_64-pc-windows-gnu`）

### 常用指令

```powershell
# 複製專案
git clone https://github.com/begin0808/SmartRecorder.git
cd SmartRecorder

# 安裝前端依賴
npm install

# 啟動開發模式
npm run tauri dev

# 執行 Rust 音訊引擎單元測試
cd src-tauri
cargo test -- --nocapture

# 建置獨立正式版執行檔（約 5 MB）
npm run tauri build -- --no-bundle
```

---

## 技術架構

- **桌面框架**：[Tauri v2](https://v2.tauri.app/)
- **音訊引擎（Rust）**：Windows 原生 WASAPI Loopback / Process Loopback / Capture (`windows` crate)、即時串流 LAME MP3 編碼 (`mp3lame-encoder`)、WAV (`hound`)
- **前端介面**：React 19 + TypeScript + Tailwind CSS v4 + HTML5 Canvas

---

## 授權條款

本專案原始碼採用 [MIT License](LICENSE) 開源授權。

### 第三方開源元件致謝
- **LAME MP3 Encoder**（透過 `mp3lame-encoder` / `mp3lame-sys`）：採用 LGPL-2.0 授權。
- **Tauri / React / Tailwind CSS / Lucide Icons**：分別採用其各自之 MIT / Apache-2.0 / ISC 授權。
