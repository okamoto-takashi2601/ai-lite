# AI Lite

[日本語](#日本語) · [Tiếng Việt](#tiếng-việt) · [English](#english)

## 日本語

重い AI / PDF ファイルを開き、不要な線を削除して軽量な PDF として保存する Windows 用の超軽量ツールです。

- 対応: PDF、PDF 互換の AI（Illustrator 9 以降）、Illustrator 形式の EPS / 旧 AI（PostScript）。他のソフト（CorelDRAW 等）が出力した EPS は未対応
- 線をクリック: 同じ種類（色・太さ・破線）の線をすべて選択。Ctrl+クリックで 1 本のみ
- ドラッグで範囲選択、Delete で削除、Ctrl+Z で元に戻す、ホイールでズーム、中/右ボタンドラッグで移動
- フィルタ: 線の色、短いパス、細い線、重複パス、塗りのみ
- テキスト（寸法・注記）を画面に表示できます（表示のみ）。保存は PDF（ベクター）で、テキストと画像は保存されません
- 言語: 日本語 / Tiếng Việt / English（上部のメニューで切替）
- 自動更新: 起動時に新しいバージョンを確認し、ボタン 1 つで更新できます

[Releases](../../releases) から `ai-lite.exe` をダウンロードして実行してください（インストール不要）。

## Tiếng Việt

Ứng dụng Windows siêu nhẹ để mở file AI / PDF nặng, xoá các đường nét không cần thiết và lưu thành PDF nhẹ.

- Hỗ trợ: PDF, AI dạng PDF (Illustrator 9 trở lên), EPS / AI cũ kiểu PostScript do Illustrator tạo ra. Chưa hỗ trợ EPS từ phần mềm khác (CorelDRAW...)
- Nhấp vào một nét: chọn tất cả nét cùng loại (màu, độ dày, nét đứt). Ctrl+nhấp: chỉ 1 path
- Kéo để chọn khung, Delete để xoá, Ctrl+Z để hoàn tác, lăn chuột để zoom, kéo chuột giữa/phải để di chuyển
- Bộ lọc: màu nét, path ngắn, nét mảnh, path trùng, path chỉ có fill
- Hiển thị chữ và số kích thước trên màn hình (chỉ để xem). Lưu ra PDF vector; chữ và ảnh không được lưu
- Ngôn ngữ: 日本語 / Tiếng Việt / English (đổi ở menu trên cùng)
- Tự cập nhật: khi mở app sẽ kiểm tra bản mới và cập nhật chỉ với một nút bấm

Tải `ai-lite.exe` ở mục [Releases](../../releases) và chạy trực tiếp, không cần cài đặt.

## English

A very lightweight Windows tool that opens heavy AI / PDF files, lets you delete unneeded strokes, and saves a slim PDF.

- Supports PDF, PDF-based AI (Illustrator 9+), and Illustrator-generated EPS / legacy PostScript AI. EPS from other software (CorelDRAW, etc.) is not supported
- Click a stroke: selects every stroke of the same type (color, width, dash). Ctrl+click selects one path
- Drag to box-select, Delete to remove, Ctrl+Z to undo, wheel to zoom, middle/right drag to pan
- Filters: stroke color, short paths, thin strokes, duplicate paths, fill-only paths
- Shows text and dimension labels on screen (view only). Saves vector PDF; text and images are not kept
- Languages: 日本語 / Tiếng Việt / English (switch in the top bar)
- Auto-update: checks for a new version on startup and updates with one click

Download `ai-lite.exe` from [Releases](../../releases) and run it; no installation needed.

## Build

```
cargo build --release
```

## Author

Okamoto Takashi - okatech0311@gmail.com - https://www.okadev.jp
