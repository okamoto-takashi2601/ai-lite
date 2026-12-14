#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    Ja,
    Vi,
    En,
}

impl Lang {
    pub const ALL: [(Lang, &'static str); 3] = [(Lang::Ja, "日本語"), (Lang::Vi, "Tiếng Việt"), (Lang::En, "English")];

    fn code(self) -> &'static str {
        match self {
            Lang::Ja => "ja",
            Lang::Vi => "vi",
            Lang::En => "en",
        }
    }

    fn parse(s: &str) -> Option<Lang> {
        match s.trim().to_lowercase().get(..2)? {
            "ja" => Some(Lang::Ja),
            "vi" => Some(Lang::Vi),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    fn user_file() -> Option<std::path::PathBuf> {
        Some(std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("ai-lite").join("lang.txt"))
    }

    pub fn load() -> Lang {
        let install = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("lang.txt")));
        [Self::user_file(), install]
            .into_iter()
            .flatten()
            .find_map(|f| std::fs::read_to_string(f).ok().and_then(|s| Lang::parse(&s)))
            .unwrap_or(Lang::En)
    }

    pub fn save(self) {
        if let Some(f) = Self::user_file() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, self.code());
        }
    }

    pub fn t(self, key: &str) -> &'static str {
        let i = self as usize;
        TABLE.iter().find(|(k, _)| *k == key).map(|(_, v)| v[i]).unwrap_or("?")
    }

    pub fn f(self, key: &str, args: &[String]) -> String {
        let mut out = String::new();
        let mut it = args.iter();
        for (n, part) in self.t(key).split("{}").enumerate() {
            if n > 0 {
                out += it.next().map(String::as_str).unwrap_or("");
            }
            out += part;
        }
        out
    }
}

const TABLE: &[(&str, [&str; 3])] = &[
    ("help_btn", ["ヘルプ", "Hướng dẫn", "Help"]),
    ("help_body", ["■ ファイルを開く\n「開く...」を押すか、ファイルをウィンドウにドロップします。PDF、AI（PDF形式）、Illustrator で作成された EPS / 旧 AI に対応しています。\n\n■ 表示\nホイールでズーム。中ボタンまたは右ボタンのドラッグで移動。F キーまたは「全体表示」で全体を表示します。\n\n■ 線の選択\n線をクリック: 同じ種類（同じ色・太さ・破線）の線をすべて選択。Ctrl+クリック: 1 本だけ選択。左ドラッグ: 枠に完全に入るパスを選択。Shift で追加、Esc で選択解除。\n\n■ 線の削除\nDelete キーまたは「選択を削除」。「選択以外を削除」は選択範囲以外をすべて削除します。Ctrl+Z または「元に戻す」で復元します。\n\n■ フィルタ（左側）\n線の色、塗りのみのパス、指定の長さより短いパス、指定の太さより細い線、重複パスを削除できます。\n\n■ 保存\n「PDF保存...」で軽量化したファイルを保存します。「線のみ保存（塗りを除外）」を使うとファイルが大幅に軽くなります。文字と画像は PDF に保存されません。Noda Online Cad で読み込むには「Noda Online Cad エンティティ」を 10 万未満にしてください。\n\n■ 更新\n新しいバージョンがあると、上部に緑のバーが表示されます。「今すぐ更新」を押すと自動で更新されます。", "■ Mở file\nBấm \"Mở...\" hoặc kéo thả file vào cửa sổ. Hỗ trợ PDF, AI (dạng PDF), EPS / AI cũ do Illustrator tạo ra.\n\n■ Xem\nLăn chuột để zoom. Kéo chuột giữa hoặc chuột phải để di chuyển. Phím F hoặc nút \"Vừa khung\" để xem toàn bộ.\n\n■ Chọn nét\nNhấp vào một nét: chọn tất cả nét cùng loại (cùng màu, độ dày, nét đứt). Ctrl+nhấp: chỉ chọn 1 path. Kéo chuột trái: chọn các path nằm trọn trong khung. Giữ Shift để thêm vào vùng đã chọn. Esc để bỏ chọn.\n\n■ Xoá nét\nNhấn Delete hoặc \"Xoá chọn\". \"Giữ vùng chọn, xoá còn lại\" xoá mọi thứ ngoài vùng đã chọn. Ctrl+Z hoặc \"Hoàn tác\" để khôi phục.\n\n■ Bộ lọc (cột bên trái)\nXoá theo màu nét, path chỉ có fill, path ngắn hơn một độ dài, nét mảnh hơn một độ dày, và path trùng nhau.\n\n■ Lưu file\nBấm \"Lưu PDF...\" để lưu bản đã làm nhẹ. Tuỳ chọn \"Chỉ lưu nét (bỏ fill)\" giúp file nhẹ hơn nhiều. Chữ và ảnh không được lưu vào PDF. Số \"Entity Noda Online Cad\" nên dưới 100.000 để Noda Online Cad nhập được file.\n\n■ Cập nhật\nKhi có phiên bản mới, thanh màu xanh hiện ở trên cùng. Bấm \"Cập nhật ngay\" để tự cập nhật.", "■ Open a file\nPress \"Open...\" or drop a file onto the window. Supports PDF, AI (PDF-based), and EPS / legacy AI created by Illustrator.\n\n■ View\nScroll to zoom. Drag with the middle or right mouse button to pan. Press F or \"Fit\" to see everything.\n\n■ Select strokes\nClick a stroke: selects every stroke of the same type (same color, width, dash). Ctrl+click: selects one path only. Left-drag: selects paths fully inside the box. Hold Shift to add, Esc to clear the selection.\n\n■ Delete strokes\nPress Delete or \"Delete selected\". \"Keep selected, delete rest\" removes everything outside the selection. Ctrl+Z or \"Undo\" restores them.\n\n■ Filters (left panel)\nDelete by stroke color, fill-only paths, paths shorter than a length, strokes thinner than a width, and duplicate paths.\n\n■ Save\nPress \"Save PDF...\" to save the slimmed file. \"Save strokes only (drop fills)\" makes the file much lighter. Text and images are not saved to the PDF. Keep \"Noda Online Cad entities\" under 100,000 so Noda Online Cad can import the file.\n\n■ Update\nWhen a new version exists, a green bar appears at the top. Press \"Update now\" to update automatically."]),
    ("close", ["閉じる", "Đóng", "Close"]),
    ("upd_avail", ["新しいバージョン {} があります", "Có phiên bản mới {}", "New version {} is available"]),
    ("upd_btn", ["今すぐ更新", "Cập nhật ngay", "Update now"]),
    ("upd_busy", ["更新中...", "Đang cập nhật...", "Updating..."]),
    ("upd_fail", ["更新に失敗しました: {}", "Cập nhật thất bại: {}", "Update failed: {}"]),
    ("tab_edit", ["編集", "Chỉnh sửa", "Editor"]),
    ("tab_about", ["情報", "Giới thiệu", "About"]),
    ("about_desc", ["AI / PDF の線を削除して軽量化するツール", "Công cụ làm nhẹ file AI / PDF bằng cách xoá đường nét", "Lightweight tool to slim down AI / PDF files by deleting strokes"]),
    ("version", ["バージョン", "Phiên bản", "Version"]),
    ("developer", ["開発者", "Nhà phát triển", "Developer"]),
    ("open", ["開く...", "Mở...", "Open..."]),
    ("save", ["PDF保存...", "Lưu PDF...", "Save PDF..."]),
    ("del_sel", ["選択を削除 ({})", "Xoá chọn ({})", "Delete selected ({})"]),
    ("keep_sel", ["選択以外を削除", "Giữ vùng chọn, xoá còn lại", "Keep selected, delete rest"]),
    ("undo", ["元に戻す", "Hoàn tác", "Undo"]),
    ("fit", ["全体表示", "Vừa khung", "Fit"]),
    ("no_file", ["ファイルが開かれていません", "Chưa mở file", "No file open"]),
    ("page", ["ページ: {} x {} mm", "Trang: {} x {} mm", "Page: {} x {} mm"]),
    ("total", ["全パス数: {}", "Tổng path: {}", "Total paths: {}"]),
    ("remain", ["残り: {}", "Còn lại: {}", "Remaining: {}"]),
    ("will_save", ["保存対象: {}", "Sẽ lưu: {}", "To be saved: {}"]),
    ("entity", ["Noda Online Cad エンティティ ≈ {} (10万超は拒否)", "Entity Noda Online Cad ≈ {}  (từ chối trên 100.000)", "Noda Online Cad entities ≈ {}  (rejected above 100,000)"]),
    ("skipped", ["画像/シェーディング{}件は無視されます", "Bỏ qua {} ảnh/shading", "Skipped {} image/shading"]),
    ("show_text", ["文字を表示 ({})", "Hiện chữ ({})", "Show text ({})"]),
    ("text_note", ["文字は表示のみで、PDFには保存されません", "Chữ chỉ để xem, không được lưu vào PDF", "Text is view-only and is not saved to the PDF"]),
    ("strokes_only", ["線のみ保存 (塗りを除外)", "Chỉ lưu nét (bỏ fill)", "Save strokes only (drop fills)"]),
    ("by_color", ["線の色で削除", "Xoá theo màu nét", "Delete by stroke color"]),
    ("fill_only", ["塗りのみ: {}", "Chỉ có fill: {}", "Fill only: {}"]),
    ("del", ["削除", "Xoá", "Delete"]),
    ("short_h", ["短いパスを削除", "Xoá path ngắn", "Delete short paths"]),
    ("shorter", ["長さ未満", "Dài dưới", "Shorter than"]),
    ("del_short", ["短いパス{}件を削除", "Xoá {} path ngắn", "Delete {} short paths"]),
    ("thin_h", ["細い線を削除", "Xoá nét mảnh", "Delete thin strokes"]),
    ("thinner", ["太さ未満", "Dày dưới", "Thinner than"]),
    ("del_thin", ["細い線{}件を削除", "Xoá {} path nét mảnh", "Delete {} thin paths"]),
    ("del_dup", ["重複パスを削除", "Xoá path trùng nhau", "Delete duplicate paths"]),
    ("hint0", ["PDF / AI / EPS ファイルをドロップするか「開く」を押してください", "Kéo thả file PDF / AI / EPS vào đây hoặc bấm Mở", "Drop a PDF / AI / EPS file here or press Open"]),
    ("opening", ["開いています...", "Đang mở...", "Opening..."]),
    ("opened", ["{} を開きました ({} パス)", "Đã mở {} ({} path)", "Opened {} ({} paths)"]),
    ("deleted", ["{} パスを削除しました", "Đã xoá {} path", "Deleted {} paths"]),
    ("undone", ["{} パスを元に戻しました", "Đã hoàn tác {} path", "Restored {} paths"]),
    ("saved", ["{} パス、{} KB を保存しました", "Đã lưu {} path, {} KB", "Saved {} paths, {} KB"]),
    ("picked", ["同じ種類の線を{}件選択", "Đã chọn {} path cùng loại", "Selected {} paths of the same type"]),
    ("help", ["クリック: 同じ線を選択 · Ctrl+クリック: 1本 · ドラッグ: 範囲選択 · Shift: 追加 · 中/右ドラッグ: 移動 · ホイール: ズーム", "Nhấp: chọn cả loại nét · Ctrl+nhấp: 1 path · kéo: chọn khung · Shift: thêm · chuột giữa/phải: di chuyển · lăn: zoom", "Click: select same stroke type · Ctrl+click: one path · drag: box select · Shift: add · middle/right drag: pan · wheel: zoom"]),
    ("draw_ms", ["描画 {} ms", "vẽ {} ms", "draw {} ms"]),
    ("err_nopdf", ["開けません: PDF / Illustrator の AI・EPS ではありません", "Không mở được: không phải PDF hoặc AI/EPS của Illustrator", "Cannot open: not a PDF or Illustrator AI/EPS file"]),
];
