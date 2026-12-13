# Kế Hoạch Dự Án audio2md (Tối Ưu Tư Duy MVP)

## I. Cập Nhật Tư Duy Xử Lý (MVP - Chi phí thấp, Tốc độ cao)
Hệ thống ưu tiên việc lấy **phụ đề (subtitles/transcript) có sẵn** bằng `yt-dlp` đối với các link mxh (Youtube...).
- Nếu `yt-dlp` tìm thấy phụ đề, hệ thống sẽ tự động bóc văn bản ra, chuyển thẳng thành bản Nguyên tác (`_raw.md`) và **bỏ qua hoàn toàn việc tải âm thanh cũng như việc gọi API Gemini Audio**, tiết kiệm tối đa thời gian và chi phí API.
- Chỉ khi `yt-dlp` KHÔNG lấy được phụ đề (hoặc đó là file cục bộ có sẵn), hệ thống mới tải file `.mp3` và đẩy qua **Gemini Flash** để "nghe" và bóc băng.

## II. Nguyên Tắc Bảo Toàn Dữ Liệu
- Bước "Raw": Bắt buộc giữ nguyên tác 100% (file lưu với tên `[Tên]_raw.md`).
- Bước "Refine": Chỉ file tinh luyện mới bị cắt gọt theo format 4 phần (Tiêu đề, Tóm tắt, Bài học, Trích dẫn), lưu với tên `[Tên]_refine.md`.

## III. Chuẩn Bị & Cài Đặt
- Chạy `build-audio2md.bat`. Chọn Menu [1] để tự động tạo `.venv` và cài thư viện.
- Nhập API Key Gemini vào file `.env`.
- Tận hưởng quy trình xử lý 4 Menu (Video, Audio, Link).

## IV. Lỗi liên kết trong build-audio2md.md (phát hiện 12/10/2026)

### IV.1. Các lỗi đã rà soát
Rà toàn bộ `data/input/build-audio2md.md` bằng cách đếm cột (`|`) và đối chiếu từng wikilink `[[...]]` với tên file thật trong `data/output/`.

| # | Dòng (STT) | Lỗi | Nguyên nhân | Trạng thái |
|---|---|---|---|---|
| 1 | STT 107, 106 (`Nobel Economist...`, `Can Vietnam be the new Singapore?`) | Cột Refine trống, chỉ có Raw | Hai link mới nhất lấy được phụ đề qua yt-dlp (đúng thiết kế mục I), nhưng bước gọi Gemini tinh luyện (`refine_content`) sau đó không trả về nội dung — không có log nào trong `history/` ghi lại nguyên nhân (file log gần nhất là 09/2026, từ máy khác). Khả năng cao là lỗi tạm thời của API (hết quota Free, 503) tại thời điểm chạy | **Chưa sửa** — cần chạy lại Menu 4 cho 2 link này để thử refine lại; không tự chạy vì tốn API và cần `.env` của người dùng |
| 2 | STT 2 (`First Taste of Vietnam!...`) | Dòng bị lệch cột: cột "Tên file" dính luôn phần `_raw]]` (mất dấu `!` và dấu `[[` mở), cột "Thời gian" bị thế bằng link Refine, cột "Raw" bị thế bằng chữ "Done" | Lỗi thao tác tay từ rất lâu (xuất hiện xuyên suốt lịch sử git, không phải lỗi mới) — có khả năng một lần sửa tay làm mất một dấu `|` | **Đã sửa**: khôi phục đúng 6 cột theo tên file thật trên đĩa, lấy mốc thời gian từ ngày tạo file (`git log`: 28/08/26 02:34:05) |
| 3 | STT 90 (`20K views · 1.3K reactions...`) | Link Raw trỏ tới file không còn tồn tại | File `20K views · 1.3K reactions_raw.md` bị xóa tay ở commit `357a1b8` (27/09/2026), chỉ còn file Refine — vi phạm "Nguyên Tắc Bảo Toàn Dữ Liệu" ở mục II (Raw phải giữ 100%) | **Đã sửa**: thay link Raw bằng chú thích "(Raw đã bị xóa ..., xem lịch sử git)", đổi Status thành "Refine only" để không còn hiện link đỏ trong Obsidian |
| 4 | Nhiều file trong `data/output/` | File mồ côi: tồn tại trên đĩa nhưng không dòng nào trong bảng trỏ tới (ví dụ `How to study English as a busy person _ The English Podcast_*.md`, `66M views · 781K reactions_*.md`, `vo cuc- am duong_*.md`, `NÂNG CẤP_ GIỌNG NÓI...`, `Sự Kiện Ngày 11.9_*.md`, `12 chữ giúp nhìn thấu...`) | Tiêu đề lấy từ yt-dlp/Facebook đổi nhẹ giữa các lần chạy lại (số lượt xem/reaction tăng lên, hoặc kênh trả về caption khác) khiến `sanitize_filename` sinh ra tên file mới, để lại bản cũ làm rác | **Chưa xóa** — chờ áp dụng quy ước đặt tên NNN ở mục IV.2 rồi xử lý theo lô, giống cách `rename-management.md` xử lý "bản trùng MD5" ở `C:\Addins` (không tự xóa khi chưa duyệt) |

### IV.2. Quy ước đặt tên mới: `NNN_Ten_raw.md` / `NNN_Ten_refine.md`
Tham khảo logic của `C:\Addins\rename-management.md` (C5: tên không dấu, độ dài giới hạn; C6: số đứng trước để sắp xếp và tránh trùng tên) để áp cho `data/output/`. Mục tiêu: số `NNN` neo file vào đúng dòng trong bảng, nên khi `sanitize_filename` sinh ra tên khác đi giữa các lần chạy (mục IV.1.4), file không còn bị "mồ côi".

- **`NNN`**: chính là STT của dòng trong `build-audio2md.md`, đệm 3 số (`007`, `090`, `107`...) vì danh sách đã vượt mốc 100. Giữ `NNN` cố định một khi đã gán — không gán lại nếu dòng bị sửa sau này.
- **`Ten`**: tên đại diện, **dài 10-40 ký tự, chỉ ký tự ASCII** (tiếng Anh, hoặc tiếng Việt đã bỏ dấu) — cách lấy khác nhau theo nguồn:
  - **YouTube**: dùng nguyên tiêu đề video (`info['title']` qua yt-dlp) như hiện tại — tiêu đề YouTube luôn là tên đại diện mô tả đúng nội dung, không cần đổi logic trước khi làm sạch.
  - **Facebook / Instagram / LinkedIn**: tiêu đề `yt-dlp` trả về cho các nền tảng này thường là số liệu tương tác ghép với caption, dạng `"{N}K views · {M}K reactions - {caption} - {Tên trang}"` (ví dụ dòng STT 90, 86, 88). Số liệu (`views`, `reactions`) đổi mỗi lần chạy lại nên không dùng làm tên được — đây chính là nguyên nhân sinh file mồ côi ở mục IV.1.4. Quy tắc:
    1. Cắt bỏ tiền tố số liệu (khớp mẫu `^[\d.,]+[KM]?\s*views?\s*[·-]\s*[\d.,]+[KM]?\s*reactions?\s*-\s*`) và cắt bỏ hậu tố `" - {Tên trang}"` cuối cùng, giữ lại đoạn caption ở giữa làm `Ten`.
    2. Nếu cắt xong `Ten` rỗng (reel/video không có caption, chỉ có số liệu) — lấy vài từ đầu của **nội dung file Raw** (transcript vừa bóc băng) làm `Ten`, đúng như yêu cầu "tên đại diện lấy từ nội dung file" khi nền tảng không cho tên đại diện dùng được.
  - **Làm sạch chung** (hàm `sanitize_filename`, áp dụng sau khi đã rút `Ten` ở trên): bỏ phần sau `|`/`#` (tên kênh/hashtag) → bỏ dấu tiếng Việt và dấu phụ Latin khác (hàm `bo_dau`: thay `đ/Đ` tay, rồi NFD + lọc ký tự tổ hợp, vd `"Hướng dẫn"` → `"Huong dan"`, `"contención"` → `"contencion"`) → bỏ emoji/ký hiệu trang trí (cùng mẫu regex dùng cho nội dung) → đổi gạch ngang dài (–, —) thành gạch ngắn `-` → bỏ ký tự cấm Windows (`\/*?:"<>|`) → cắt về tối đa 40 ký tự, ưu tiên cắt tại khoảng trắng gần nhất để không đứt giữa từ (hàm `rut_gon_ten`). Không ép tối thiểu 10 ký tự bằng cách độn thêm chữ — chỉ đạt được khi nội dung gốc đủ dài, thực tế luôn đúng vì tiêu đề/caption luôn dài hơn ngưỡng này.

### IV.3. Việc cần làm theo lô (mô hình giống rename-management.md: duyệt → script → chạy từng lô) — HOÀN THÀNH 12/10/2026 (2 vòng)
1. **Duyệt**: đã kiểm tra công thức tách `Ten` trên các dòng Facebook mẫu (STT 90, 86, 88, 84, 92...) qua `--dry-run`, kết quả đúng như kỳ vọng (ví dụ STT 90 và 92 cùng nội dung "Con gái không nên trực tiếp quá..." nhưng khác STT nên không trùng tên).
2. **Sửa `src/main_audio2md.py`**: thêm `ten_dai_dien()` (cắt tiền tố số liệu tương tác + hậu tố tên trang cho link Facebook/Instagram/LinkedIn, có fallback lấy từ nội dung Raw khi caption rỗng), `doc_stt_hien_co()` (đọc STT lớn nhất và STT đã gán theo URL trong `build-audio2md.md`), `bo_dau()` (bỏ dấu tiếng Việt/Latin khác) và `rut_gon_ten()` (cắt về tối đa 40 ký tự tại khoảng trắng gần nhất). `main()` gán `stt_gan` cho mỗi link **trước** khi tạo file, dùng `f"{stt_gan:03d}_{sanitize_filename(ten_dai_dien(...))}"` làm `file_title` (đã làm sạch dấu/emoji/độ dài qua `sanitize_filename`); `update_md_table`/`them_dong_moi` nhận thêm `stt_moi` để STT của dòng khớp đúng tiền tố NNN của file. Chỉ áp dụng cho link (`is_url(item)`), không đổi tên file cục bộ. Đã chạy `tests/test_audio2md.py` (12/12 đạt) sau cả hai lần sửa. **Đã kiểm chứng trên dữ liệu thật**: trong lúc sửa code, các lần chạy Menu 4 song song của người dùng (STT 108, 109) tự ra đúng file `108_...`/`109_...` theo quy ước mới.
3. **Viết script đổi tên hồi tố**: `src/rename_output_files.py` — đọc `build-audio2md.md`, tính `NNN_Ten` cho từng dòng bằng đúng `ten_dai_dien()`/`sanitize_filename()` import từ `main_audio2md.py` (bảo đảm nhất quán giữa file mới và file đổi tên hồi tố), đổi tên vật lý bằng `os.replace` (không dùng `git mv` thuần vì vài file mới tạo chưa được `git add`) rồi `git add -A data/output/` một lần ở cuối để git tự nhận diện rename. Có `--dry-run`; dòng nào wikilink không khớp file nào trên đĩa thì báo `[WARN]` và bỏ qua, không đoán tên.
4. **Đã chạy 2 vòng**: Vòng 1 (tên chỉ thêm `NNN_`, chưa bỏ dấu): 211 file. Vòng 2 (sau khi thêm bỏ dấu + giới hạn 40 ký tự vào `sanitize_filename`): `--dry-run` báo thêm 132 file cần đổi (tên vòng 1 còn dấu hoặc dài hơn 40), chạy thật khớp dry-run, 0 bị bỏ qua. Kiểm tra cuối: đối chiếu toàn bộ wikilink với file trên đĩa — **0 link gãy**; đối chiếu STT trong bảng với tiền tố `NNN` của cả 2 file Raw/Refine mỗi dòng — **0 lệch, 0 thiếu tiền tố**; quét toàn bộ tên file trong `data/output/` (trừ file mồ côi) — không còn tên nào có dấu hoặc dài hơn 40 ký tự (phần `Ten`, không tính tiền tố `NNN_` và hậu tố `_raw`/`_refine`).
5. **File mồ côi đã xử lý xong 12/10/2026** (TS. Hà đã duyệt):
   - 3 nội dung chưa từng có dòng trong bảng (đọc dòng `> **Reference:**` đầu mỗi file Raw để lấy lại URL): `12 chữ giúp nhìn thấu kẻ giả nhân giả nghĩa bên cạnh bạn` (STT 110), `Sự Kiện Ngày 11.9` (STT 111), `NÂNG CẤP_ GIỌNG NÓI - GIAO TIẾP - THUYẾT TRÌNH - NGÔN TỪ` (STT 112) — đã thêm dòng mới vào bảng rồi chạy `rename_output_files.py` để ra tên `NNN_Ten` chuẩn.
   - 3 nội dung là bản trùng của dòng đã có sẵn (cùng URL, đối chiếu `> **Reference:**`): `66M views · 781K reactions` trùng STT 86, `How to study English as a busy person _ The English Podcast` trùng STT 15, `The Powerful Speech...-cce91ef8` trùng STT 28 (chỉ có Raw) — đã `git rm` cả 5 file sau khi TS. Hà duyệt xóa.
   - `vo cuc- am duong` (nguồn file cục bộ `.mp4`, không phải link — thời điểm 12/10/2026 file cục bộ chưa ghi vào bảng; **từ 13/12/2026 đã thêm thành dòng STT 116, xem mục V**): giữ nguyên tên, 16 ký tự không dấu, không cần đổi.
   - Kiểm tra cuối: 0 link gãy, 0 tên file sai quy ước (dấu/quá 40 ký tự) trong các file có dòng trong bảng, 0 lệch STT, chỉ còn `vo cuc- am duong` là "mồ côi" đúng thiết kế (file cục bộ).

## V. audio2md.html (13/12/2026)

### V.1. Thiết kế
Một trang `audio2md.html` duy nhất ở gốc repo, chạy offline hoàn toàn (không CDN, không font mạng): **tab = chủ đề, tab con = bài viết**. Nguồn vẫn là file md; HTML luôn được dựng lại từ `data/input/build-audio2md.md` + `data/output/*.md` + `data/html/topics.json`, không sửa tay.

| Thành phần | Cách làm |
|---|---|
| Tab | Mỗi chủ đề trong `topics.json` (xếp theo `order`) có ít nhất một bài là một tab, nhãn kèm số bài. Bài chưa gán, hoặc gán vào id không có trong `topics`, rơi vào tab cuối **Chưa phân loại** |
| Tab con | Nhãn `NNN · tiêu đề ngắn` (tối đa 38 ký tự, tiêu đề đủ ở `title`), xếp STT giảm dần (bài mới lên đầu). Id pane là `b{NNN}` nên link `audio2md.html#b115` mở đúng bài |
| Nội dung bài | Dòng meta (STT, link gốc hoặc "Tệp cục bộ", thời gian, chủ đề) → bản Refine (dòng `# ...` đầu thành lede, phần còn lại qua `fn md`) → `<details>` **Bản Raw (nguyên tác)** thu gọn |
| Raw | Chỉ escape HTML, giữ nguyên văn (đoạn theo dòng trống, xuống dòng → `<br>`). Nằm trong `<template>` và chỉ gắn vào DOM khi mở `<details>` để trang nhẹ (116 bài, 2,17 MB) |
| Bài thiếu Refine / Raw | Thiếu Refine: nhãn "Chưa có Refine", Raw mở sẵn. Thiếu Raw (STT 90): nhãn "Chưa có Raw" kèm chú thích trong bảng |
| An toàn | Mọi chuỗi từ md/bảng đều escape; link inline không nhận `"`/khoảng trắng trong URL; dòng `@@` trong md bài không chạy directive (chặn `@@include`); `href` escape cả dấu nháy |
| Ghi file | Ghi `audio2md.html.tmp` rồi rename (atomic), lỗi giữa chừng không làm hỏng trang cũ |
| `--strict` | Có cảnh báo thì không ghi: wikilink gãy, STT trong `topics.json` không có trong bảng, gán vào chủ đề lạ, STT trùng, dòng không có cả Raw lẫn Refine |

### V.2. File
| File | Vai trò |
|---|---|
| `resources/journal-html/assets/template.html`, `mobile-kit.html`, `NGUON.md` | Chép nguyên văn từ `E:\claude_work\.claude\skills\...` (chỉ đọc nguồn, ghi MD5 trong `NGUON.md`). Link Google Fonts trong template bị bỏ khi dựng |
| `tools/audio2md-html/` (crate Rust) | Tách từ `resources/journal-html/rust` (bản đó giữ nguyên làm tham chiếu). `src/main.rs`: lõi cũ (lệnh journal chuyển sang `audio2md-html journal ...`, template đọc từ `resources/journal-html/assets/`); `src/audio2md.rs`: lệnh `build`/`check` mới. 21 test (14 cũ + 7 mới: parser bảng, wikilink có `[ɫ]`, thứ tự tab/tab con, Chưa phân loại, bài thiếu Refine, escape `<script>`, cảnh báo strict, ghi atomic) |
| `bin/audio2md-html.exe` | Bản release đã build, commit kèm repo để máy chỉ có Python vẫn dựng được |
| `data/html/topics.json` | `{"topics":[{"id","ten","order"}], "gan":{"NNN":"id"}}`. Hiện **rỗng** (`{"topics":[],"gan":{}}`): mọi bài ở tab Chưa phân loại, chờ sếp duyệt bản phân loại |
| `src/phan_loai_chu_de.py` | Phân loại một lần bài cũ: tiêu đề + mục "Tóm tắt 3 câu" của Refine (thiếu thì đoạn đầu Raw), lô ~20 bài (116 bài = 6 lô), qua `GeminiPool`; lô sau nhận danh sách chủ đề của lô trước. Ghi `data/html/topics.draft.json` + thống kê số bài mỗi chủ đề rồi **dừng**. `--dry-run` in số lô, prompt lô 1, không gọi API |
| `src/main_audio2md.py` | Xem V.3 |
| `audio2md.bat` | Thêm `[5] Dung lai audio2md.html` (gọi thẳng exe), `[6] Mo audio2md.html`; menu link bỏ qua dòng file cục bộ (cột Link không phải `http`) |
| `tests/test_audio2md.py` | 11 test mới, Gemini mock (`FakePool`): tách `CHU_DE`, gán chủ đề có sẵn (theo id, theo tên), `MOI:` tạo chủ đề, id lạ không ghi, prompt 3 mức độ dài, `dung_html` thiếu exe, file cục bộ vào bảng với STT/NNN, giả lập Menu 4 + exe thật (bài mới vào đúng tab, `MOI:` tạo tab mới), `phan_loai_chu_de` (tóm tắt, gộp lô, `--dry-run` không gọi API) |

### V.3. Sửa `src/main_audio2md.py`
- **Prompt Refine theo độ dài** (`tao_prompt_refine`, chỉ cho bài mới; bài cũ giữ nguyên): dưới 8.000 ký tự giữ nguyên prompt cũ; 8.000-30.000 thêm `## 2. Dàn ý chi tiết` (mỗi phần `###`, 3-5 ý), Bài học 6-10 bullet; trên 30.000 dàn ý theo phần/chương 4-8 ý kèm ví dụ, số liệu, Bài học 10-15, Trích dẫn 3-5 câu. Vẫn song ngữ, phần Anh cùng cấu trúc phần Việt.
- **Chủ đề ngay trong lời gọi Refine** (không thêm lần gọi): prompt kèm danh sách chủ đề từ `topics.json`, yêu cầu dòng cuối `CHU_DE: <id>` hoặc `CHU_DE: MOI: <Tên>`. `tach_chu_de()` cắt dòng này trước khi ghi md (md sạch như cũ); `gan_chu_de(stt, chu_de)` ghi `gan` vào `topics.json` (ghi atomic), `MOI:` tạo chủ đề mới (id = slug qua `bo_dau()`, `order` = lớn nhất + 1; trùng tên chủ đề có sẵn thì dùng lại), id lạ chỉ `[WARN]` và để bài ở Chưa phân loại. `refine_content` nay trả `(co_refine, chu_de)`.
- **File cục bộ** (Menu 2/3): gán STT/NNN như link, khóa là tên file gốc (`khoa_item()`: link → `canonical_url`, file → `basename`, không phân biệt hoa thường); `update_md_table` ghi tên file gốc vào cột Link. Dòng đã có thì giữ STT và tên file đang trỏ tới (`ten_file_trong_bang()`), nên `vo cuc- am duong` không bị tạo lại thành `NNN_...`.
- **Cuối `main()`**: `dung_html()` chạy `bin/audio2md-html.exe build --root <repo>`; thiếu exe hoặc lỗi chỉ in `[WARN]`, không ảnh hưởng md.

### V.4. Dữ liệu cũ, lệnh, kiểm tra
- Thêm dòng **STT 116** cho file cục bộ `vo cuc- am duong.mp4` vào bảng (thời gian lấy từ ngày tạo file trong git: 27/09/26 00:51:50). **Không đổi tên file md**: wikilink trỏ đúng tên hiện có `[[vo cuc- am duong_raw]]`, `[[vo cuc- am duong_refine]]` (không có tiền tố NNN). `src/rename_output_files.py` đã được bổ sung điều kiện bỏ qua dòng không phải URL, nên chạy lại cũng không đổi tên hai file này.
- Các dòng cũ của bảng và các file `data/output/*.md` cũ không bị sửa (`git diff data/output` rỗng).

| Lệnh | Kết quả 13/12/2026 |
|---|---|
| `cd tools\audio2md-html && cargo test` | `test result: ok. 21 passed; 0 failed` |
| `C:\Addins\.venv\Scripts\python.exe -m unittest discover -s tests` (máy chưa có pytest) | Sau khi sửa lỗi vòng chấm 1: 40 test, 38 đạt; 2 lỗi có sẵn từ trước, không liên quan: `test_gui` tìm chuỗi `python src\chon_video_kenh.py` (bat đã đổi sang `"%PY%"`), `test_save_mp4` đọc `save-mp4.bat` không có trong repo |
| `python src\phan_loai_chu_de.py --dry-run` | 116 bài, 6 lô, không gọi API |
| `bin\audio2md-html.exe build --root E:\GIT\audio2md --strict` | `ok audio2md.html 2170791 bytes; tab 1; subtab 116; bai 116; chua phan loai 116; canh bao 0` |
| Chrome headless, chặn mạng, khung 390 px | 116 pane, bấm tab con đổi pane đúng, Raw gắn vào khi mở `<details>`, 0 lỗi console |

### V.5. Trạng thái
- **Chờ sếp**: chạy thật `python src\phan_loai_chu_de.py` (lần gọi Gemini duy nhất, 6 lô), duyệt và sửa `data/html/topics.draft.json`, đổi tên thành `data/html/topics.json`, rồi `audio2md.bat` → `[5]` (hoặc `bin\audio2md-html.exe build --root . --strict`).
- Sau đó mỗi lần chạy Menu 2/3/4, bài mới tự vào đúng tab (hoặc tạo tab mới qua `MOI:`), HTML tự dựng lại cuối `main_audio2md.py`, không cần agent.
- **Kết quả chấm vòng 1 (evaluator Opus, tách riêng, 13/12/2026): 9,5/10 — ĐẠT** (ngưỡng ≥ 9; chi tiết `data/review/cham-audio2md-html.json`). Test 2/2, build --strict 2/2, HTML offline + escape 2/2, giả lập Menu 4 1,5/2, bảo toàn dữ liệu 1/1, mục V 1/1.
- Các lỗi evaluator nêu, **đã sửa sau vòng 1** (có test mới, 40 test / 38 đạt, 2 lỗi có sẵn từ trước):
  1. (Trung bình) `topics.json` hỏng JSON thì `gan_chu_de` ghi đè mất chủ đề → `doc_topics(strict=True)`: file có mà đọc lỗi thì `[WARN]`, không ghi.
  2. (Thấp) `tach_chu_de` chỉ cắt khối dòng cuối, nhận dạng `- CHU_DE:`, bỏ khối ``` chỉ chứa CHU_DE, không cắt nhầm dòng giữa bài.
  3. (Thấp) `MOI:` trùng slug nhưng khác tên → id thêm hậu tố `-2`, `-3`, không gộp nhầm.
  4. (Thấp) `audio2md.bat`: chọn `[A]`/số STT của dòng file cục bộ không còn ghi dòng rỗng ("ECHO is off.") vào danh sách (`if defined link[%%i]`).
  5. (Thấp) Mục IV.5 đã cập nhật cho khớp V.4; `rename_output_files.py` bỏ qua dòng không phải URL.
