import os
import sys
import time
import unicodedata
import urllib.parse
import re
import glob
import json
import subprocess
import yt_dlp

BASE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INPUT_DIR = os.path.join(BASE_DIR, 'data', 'input')
OUTPUT_DIR = os.path.join(BASE_DIR, 'data', 'output')
MP4_DIR = os.path.join(BASE_DIR, 'data', 'mp4')
MP3_DIR = os.path.join(BASE_DIR, 'data', 'mp3')
# audio2md.html: chu de (tab) va cach gan bai -> chu de; dung bang bin/audio2md-html.exe
TOPICS_FILE = os.path.join(BASE_DIR, 'data', 'html', 'topics.json')
HTML_EXE = os.path.join(BASE_DIR, 'bin', 'audio2md-html.exe')

# Đọc .env nội bộ để hỗ trợ cả dạng chuẩn KEY=VALUE và cấu hình save-mp4: Yes.
def load_project_env():
    try:
        with open(os.path.join(BASE_DIR, '.env'), encoding='utf-8') as config:
            for line in config:
                match = re.match(r'^\s*([A-Za-z_][A-Za-z0-9_-]*)\s*[:=]\s*(.*?)\s*(?:#.*)?$', line)
                if match:
                    key, value = match.groups()
                    os.environ.setdefault(key.replace('-', '_').upper(), value.strip())
    except OSError:
        pass

load_project_env()

def env_yes(key, custom_key):
    """Accept normal dotenv keys and the documented save-mp4/save-mp3 keys."""
    value = os.environ.get(key, '')
    if value:
        return value.strip().lower() == 'yes'
    return os.environ.get(custom_key.replace('-', '_').upper(), '').strip().lower() == 'yes'

from gemini_pool import GeminiPool

FORCE_OVERWRITE = os.environ.get("FORCE_OVERWRITE", "0") == "1"
SAVE_MP4 = env_yes("SAVE_MP4", "save-mp4")
SAVE_MP3 = env_yes("SAVE_MP3", "save-mp3")

# Gioi han do phan giai video nguon, khong ma hoa lai. Mac dinh 1080p.
MP4_MAX_HEIGHT = os.environ.get('MP4_MAX_HEIGHT', '1080').strip()
if MP4_MAX_HEIGHT not in ('720', '1080'):
    print(f"[WARN] MP4_MAX_HEIGHT={MP4_MAX_HEIGHT!r} khong hop le; dung 1080.")
    MP4_MAX_HEIGHT = '1080'

try:
    MP4_FILENAME_LIMIT = int(os.environ.get('MP4_FILENAME_LIMIT', '150'))
except ValueError:
    MP4_FILENAME_LIMIT = 150
if not 80 <= MP4_FILENAME_LIMIT <= 180:
    print(f"[WARN] MP4_FILENAME_LIMIT={MP4_FILENAME_LIMIT!r} khong hop le; dung 150.")
    MP4_FILENAME_LIMIT = 150


def mp4_output_template():
    """Bound default media titles before yt-dlp opens a Windows .part file."""
    return f'%(title).{MP4_FILENAME_LIMIT}B.%(ext)s'


def mp4_format(max_dimension):
    """Best MP4 source capped for landscape and portrait videos alike."""
    return (
        f'bestvideo[height<={max_dimension}]+bestaudio/'
        f'best[height<={max_dimension}]/'
        f'bestvideo[width<={max_dimension}]+bestaudio/'
        f'best[width<={max_dimension}]/'
        # A few extractors expose only an unknown-resolution muxed format.
        'best'
    )

def is_url(string):
    try:
        result = urllib.parse.urlparse(string)
        return all([result.scheme, result.netloc])
    except:
        return False

def canonical_url(value):
    """Return one stable key for a media URL, ignoring harmless trackers."""
    parsed = urllib.parse.urlsplit(value.strip())
    host = parsed.netloc.lower().removeprefix('www.')
    path = parsed.path.rstrip('/')

    # A YouTube video can be expressed as youtu.be, /watch, or /shorts.
    if host in ('youtube.com', 'm.youtube.com', 'youtu.be'):
        video_id = ''
        if host == 'youtu.be':
            video_id = path.lstrip('/').split('/')[0]
        elif path == '/watch':
            video_id = urllib.parse.parse_qs(parsed.query).get('v', [''])[0]
        elif path.startswith('/shorts/'):
            video_id = path.split('/')[2]
        if video_id:
            return f'youtube:{video_id}'

    query = urllib.parse.parse_qsl(parsed.query, keep_blank_values=True)
    query = [(key, val) for key, val in query
             if not key.lower().startswith('utm_') and key.lower() not in ('fbclid', 'si', 'pp')]
    normalized_query = urllib.parse.urlencode(query)
    return urllib.parse.urlunsplit((parsed.scheme.lower(), host, path, normalized_query, ''))

def youtube_extraction_url(value):
    """Strip tracking parameters before handing a YouTube URL to yt-dlp."""
    parsed = urllib.parse.urlsplit(value.strip())
    host = parsed.netloc.lower().removeprefix('www.')
    if host == 'youtu.be':
        video_id = parsed.path.lstrip('/').split('/')[0]
    elif host in ('youtube.com', 'm.youtube.com') and parsed.path == '/watch':
        video_id = urllib.parse.parse_qs(parsed.query).get('v', [''])[0]
    elif host in ('youtube.com', 'm.youtube.com') and parsed.path.startswith('/shorts/'):
        video_id = parsed.path.split('/')[2]
    else:
        video_id = ''
    if video_id:
        return f'https://www.youtube.com/watch?v={video_id}'
    return value.strip()

_MAU_EMOJI = re.compile(
    r'[\U0001F1E6-\U0001F1FF\U0001F300-\U0001FAFF☀-➿️‍]'
)

def bo_dau(text):
    """Bo dau tieng Viet (va chu Latin co dau khac nhu tieng Tay Ban Nha) de
    ten file chi con ky tu ASCII, an toan va de doc tren moi he dieu hanh."""
    text = text.replace('đ', 'd').replace('Đ', 'D')
    text = unicodedata.normalize('NFD', text)
    text = ''.join(c for c in text if unicodedata.category(c) != 'Mn')
    return unicodedata.normalize('NFC', text)

def rut_gon_ten(ten, do_dai_toi_da=40):
    """Cat ten dai dien ve toi da do_dai_toi_da ky tu, uu tien cat tai
    khoang trang gan nhat de khong dut giua tu."""
    ten = ten.strip()
    if len(ten) <= do_dai_toi_da:
        return ten
    cat = ten[:do_dai_toi_da]
    vi_tri_cach = cat.rfind(' ')
    if vi_tri_cach >= 15:
        cat = cat[:vi_tri_cach]
    return cat.rstrip(' .,-_')

def sanitize_filename(name):
    # Cắt bỏ phần sau dấu '|' (tên kênh) hoặc '#' (hashtag) để tên file ngắn gọn
    name = re.split(r'[|#]', name)[0].strip()
    name = bo_dau(name)
    name = _MAU_EMOJI.sub('', name)
    # Gach ngang dai (en/em dash) khong phai ASCII; doi ve gach ngan '-'.
    name = re.sub(r'[‐‑‒–—―−]', '-', name)
    clean_name = re.sub(r'[\\/*?:"<>|]', "_", name)
    clean_name = " ".join(clean_name.split())
    return rut_gon_ten(clean_name, 40)

# "{N}K views · {M}K reactions - ..." la dang tieu de Facebook/Instagram/LinkedIn
# tra ve khi khong co caption rieng; so lieu nay doi moi lan chay nen khong dung
# lam ten file duoc (xem plan-audio2md.md muc IV.2).
_MAU_THONG_KE_MANG_XA_HOI = re.compile(
    r'^\s*[\d][\d.,]*\s*[kmb]?\+?\s*(?:views?|luợt\s*xem)\s*[·-]\s*'
    r'[\d][\d.,]*\s*[kmb]?\+?\s*(?:reactions?|luợt\s*thích)\s*-\s*',
    re.IGNORECASE,
)

_HOST_MANG_XA_HOI = ('facebook.com', 'instagram.com', 'linkedin.com')

def la_link_mang_xa_hoi(url):
    host = urllib.parse.urlsplit(url).netloc.lower().removeprefix('www.').removeprefix('m.')
    return any(host == h or host.endswith('.' + h) for h in _HOST_MANG_XA_HOI)

def ten_dai_dien(url, original_title, raw_text=None):
    """Tra ve ten dai dien dung de dat ten file.

    YouTube: giu nguyen tieu de (da la ten dai dien dung). Facebook/Instagram/
    LinkedIn: cat bo tien to so lieu tuong tac va hau to '- Ten trang' cuoi
    cung, chi giu phan caption. Neu cat xong rong (reel khong caption), lay vai
    tu dau noi dung file Raw lam ten dai dien thay the.
    """
    if not la_link_mang_xa_hoi(url):
        return original_title

    co_khop = _MAU_THONG_KE_MANG_XA_HOI.match(original_title)
    ten = _MAU_THONG_KE_MANG_XA_HOI.sub('', original_title).strip() if co_khop else original_title
    if co_khop and ten and ' - ' in ten:
        ten = ten.rsplit(' - ', 1)[0].strip()

    if not ten and raw_text:
        tu = re.sub(r'\s+', ' ', raw_text).strip().split(' ')
        ten = ' '.join(tu[:12]).strip()

    return ten or original_title

def doc_stt_hien_co(md_file):
    """Doc STT lon nhat va STT da gan cho tung URL trong build-audio2md.md,
    de dat tien to NNN cho file moi khop dung dong trong bang."""
    stt_max = 0
    theo_url = {}
    if os.path.exists(md_file):
        with open(md_file, 'r', encoding='utf-8') as f:
            for line in f:
                parts = line.rstrip('\n').split('|')
                if len(parts) >= 9 and parts[1].strip().isdigit():
                    stt = int(parts[1].strip())
                    stt_max = max(stt_max, stt)
                    url_o_cot2 = parts[2].strip()
                    if url_o_cot2:
                        theo_url[khoa_item(url_o_cot2)] = stt
    return stt_max, theo_url

def khoa_item(value):
    """Khoa so khop mot dong bang: link -> canonical_url; file cuc bo (mp3/mp4,
    khong phai URL) -> ten file goc (os.path.basename), khong phan biet hoa thuong
    vi Windows cung vay."""
    value = (value or '').strip()
    if is_url(value):
        return canonical_url(value)
    return os.path.basename(value.replace('\\', '/')).lower()

_MAU_WIKILINK = re.compile(r'\[\[(.*)\]\]')

def ten_file_trong_bang(md_file, khoa):
    """Ten file (khong hau to _raw/_refine) ma dong co khoa nay dang tro toi, neu
    co. Dung cho file cuc bo da co dong trong bang (vd `vo cuc- am duong`, giu
    nguyen ten cu khong co NNN) de khong tao them file moi khi chay lai."""
    if not os.path.exists(md_file):
        return None
    with open(md_file, 'r', encoding='utf-8') as f:
        for line in f:
            parts = line.rstrip('\n').split('|')
            if len(parts) >= 9 and parts[1].strip().isdigit() and khoa_item(parts[2]) == khoa:
                for col, hau_to in ((5, '_raw'), (6, '_refine')):
                    m = _MAU_WIKILINK.search(parts[col])
                    if m and m.group(1).strip().endswith(hau_to):
                        return m.group(1).strip()[:-len(hau_to)]
    return None

def local_media_title(file_path):
    """Get the default output title from a local media filename, never from a URL."""
    return sanitize_filename(os.path.splitext(os.path.basename(file_path))[0])

def normalize_generated_text(text):
    """Keep generated Markdown plain: short hyphens, no emoji/AI icons."""
    if not text:
        return text

    # Replace en/em dashes (and the common horizontal bar variants) with '-'.
    text = re.sub(r'[\u2010\u2011\u2012\u2013\u2014\u2015\u2212]', '-', text)

    # Remove emoji and pictographic symbols so output stays suitable for plain Markdown.
    text = re.sub(
        r'[\U0001F1E6-\U0001F1FF\U0001F300-\U0001FAFF\u2600-\u27BF\uFE0F\u200D]',
        '',
        text,
    )
    return re.sub(r'[ \t]{2,}', ' ', text).strip()

def clean_subtitle(file_path):
    try:
        with open(file_path, 'r', encoding='utf-8') as f:
            lines = f.readlines()
        
        text_blocks = []
        for i, line in enumerate(lines):
            line = line.strip()
            if not line or line.startswith("WEBVTT") or line.startswith("Language:") or line.startswith("Kind:"):
                continue
            if "-->" in line:
                continue
            
            if i + 1 < len(lines) and "-->" in lines[i+1]:
                continue
                
            clean_line = re.sub(r'<[^>]+>', '', line)
            if clean_line:
                text_blocks.append(clean_line)
        
        dedup_text = []
        for t in text_blocks:
            if not dedup_text or t not in dedup_text[-1]:
                dedup_text.append(t)
        
        raw_full = " ".join(dedup_text)
        raw_full = re.sub(r'(?<=[.!?])\s+', '\n\n', raw_full)
        return raw_full
    except Exception as e:
        print(f"[WARN] Loi doc phu de: {e}")
        return None

def update_md_table(item_url, title, raw_file_name, refine_file_name, stt_moi=None):
    md_file = os.path.join(INPUT_DIR, 'build-audio2md.md')
    if not os.path.exists(md_file): 
        return
        
    # Thay the dau | thanh dau - de chong vo bang Markdown
    safe_title = title.replace('|', '-')
    
    try:
        with open(md_file, 'r', encoding='utf-8') as f:
            lines = f.readlines()
            
        matches = []
        target_key = khoa_item(item_url)
        for i, line in enumerate(lines):
            parts = line.rstrip('\n').split('|')
            if len(parts) >= 9 and parts[1].strip().isdigit() and khoa_item(parts[2]) == target_key:
                matches.append((i, parts))

        if not matches:
            # Link moi (vi du chon tu menu kenh): chen mot dong ngay duoi header
            # thay vi bo qua. Nho vay batch khong can ghi truoc dong 'Pending'.
            them_dong_moi(md_file, lines, item_url, safe_title,
                          raw_file_name, refine_file_name, stt_moi)
            return
        if len(matches) > 1:
            print(f"[WARN] Tim thay {len(matches)} dong trung link; chi cap nhat dong dau tien.")

        i, parts = matches[0]
        parts[3] = f" {safe_title} "
        parts[5] = f" [[{raw_file_name}]] "
        parts[6] = f" [[{refine_file_name}]] " if refine_file_name else " "
        parts[7] = " Done " if refine_file_name else " Raw only "
        lines[i] = "|".join(parts) + "\n"
                        
        with open(md_file, 'w', encoding='utf-8') as f:
            f.writelines(lines)
    except Exception as e:
        print(f"[WARN] Khong the cap nhat file md danh sach: {e}")

def them_dong_moi(md_file, lines, item_url, safe_title, raw_file_name, refine_file_name, stt_moi=None):
    """Chen mot dong moi ngay duoi header bang.

    stt_moi duoc truyen vao khi main() da gan truoc STT nay cho tien to NNN
    cua ten file (xem doc_stt_hien_co); neu khong co thi tu tinh = max + 1
    nhu truoc, de ham nay van dung doc lap duoc (ví du khi goi tu menu chon
    video kenh, nơi chưa co co che gan STT truoc).
    """
    stt_max = 0
    vi_tri_chen = len(lines)
    for i, line in enumerate(lines):
        parts = line.rstrip('\n').split('|')
        if len(parts) >= 9 and parts[1].strip().isdigit():
            stt_max = max(stt_max, int(parts[1].strip()))
            vi_tri_chen = min(vi_tri_chen, i)

    if vi_tri_chen == len(lines):
        # Bang chua co dong du lieu nao; chen sau header va dong ke phan cach.
        vi_tri_chen = min(2, len(lines))

    stt_ghi = stt_moi if stt_moi is not None else stt_max + 1
    thoi_gian = time.strftime('%d/%m/%y %H:%M:%S')
    refine_o = f" [[{refine_file_name}]] " if refine_file_name else " "
    trang_thai = " Done " if refine_file_name else " Raw only "
    dong_moi = "|".join([
        "", f" {stt_ghi} ", f" {item_url} ", f" {safe_title} ",
        f" {thoi_gian} ", f" [[{raw_file_name}]] ", refine_o, trang_thai, "",
    ]) + "\n"

    lines.insert(vi_tri_chen, dong_moi)
    with open(md_file, 'w', encoding='utf-8') as f:
        f.writelines(lines)
    print(f"[+] Da them vao danh sach o STT {stt_ghi}: {safe_title}")

def ghi_loi_md(item_url, reason):
    """Keep failed URLs visible and mark the row for a later retry."""
    md_file = os.path.join(INPUT_DIR, 'build-audio2md.md')
    if not os.path.exists(md_file):
        return
    try:
        with open(md_file, 'r', encoding='utf-8') as f:
            lines = f.readlines()

        target_key = canonical_url(item_url)
        found = False
        for i, line in enumerate(lines):
            parts = line.rstrip('\n').split('|')
            if len(parts) >= 9 and parts[1].strip().isdigit() and canonical_url(parts[2]) == target_key:
                parts[7] = f" Failed: {reason[:80]} "
                lines[i] = "|".join(parts) + "\n"
                found = True
                break

        if not found:
            return

        with open(md_file, 'w', encoding='utf-8') as f:
            f.writelines(lines)
        print(f"[LOI] Da danh dau link de thu lai sau: {item_url}")
    except Exception as e:
        print(f"[WARN] Khong the go dong khoi file md danh sach: {e}")

# Chi nhung thong bao thuc su tuyet doi moi coi la hong han. Rieng
# "This video is not available" KHONG thuoc nhom nay: da kiem chung 23/09/2026
# rang client web bi tu choi nhung client android van tai duoc binh thuong.
PERMANENT_ERROR_PATTERNS = (
    'private video',
    'removed by the uploader',
    'account associated with this video has been terminated',
    'members-only',
)

def loi_vinh_vien(message):
    """True khi yt-dlp bao link khong the tai duoc du co thu lai."""
    text = str(message).lower()
    return any(pattern in text for pattern in PERMANENT_ERROR_PATTERNS)

# Thu tu dua tren bang kiem chung 23/09/2026 voi link tUCyf4jvwWs.
YOUTUBE_CLIENT_FALLBACKS = ('default', 'android', 'ios', 'mweb', 'tv')

COOKIES_FROM_BROWSER = os.environ.get('YT_COOKIES_FROM_BROWSER', '').strip()

def la_link_youtube(url):
    host = urllib.parse.urlsplit(url).netloc.lower().removeprefix('www.')
    return host in ('youtube.com', 'm.youtube.com', 'youtu.be')

def opts_theo_client(base_opts, client):
    """Gan player_client cho mot ban sao cua base_opts; 'default' giu nguyen."""
    opts = dict(base_opts)
    if client == 'default':
        opts.pop('extractor_args', None)
    else:
        opts['extractor_args'] = {'youtube': {'player_client': [client]}}
    if client == 'cookies':
        opts.pop('extractor_args', None)
        opts['cookiesfrombrowser'] = (COOKIES_FROM_BROWSER,)
    return opts

def danh_sach_client(url):
    """Cac client se thu lan luot; link khong phai YouTube chi chay mot luot."""
    if not la_link_youtube(url):
        return ('default',)
    clients = list(YOUTUBE_CLIENT_FALLBACKS)
    if COOKIES_FROM_BROWSER:
        clients.append('cookies')
    return tuple(clients)

def thu_tung_client(base_opts, url, mo_ta, action, uu_tien=None):
    """Chay `action(ydl)` lan luot qua cac client, tra ve (ket_qua, client).

    `action` nhan mot YoutubeDL da cau hinh va tra ve ket qua; neu nem exception
    thi chuyen sang client ke tiep. Tra ve (None, None) khi tat ca deu that bai.
    """
    clients = danh_sach_client(url)
    if uu_tien and uu_tien in clients:
        clients = (uu_tien,) + tuple(c for c in clients if c != uu_tien)

    for client in clients:
        if len(clients) > 1:
            print(f"[INFO] {mo_ta} - thu client: {client}")
        try:
            with yt_dlp.YoutubeDL(opts_theo_client(base_opts, client)) as ydl:
                ket_qua = action(ydl)
            print(f"[SUCCESS] {mo_ta} - dung client: {client}")
            return ket_qua, client
        except Exception as e:
            print(f"[WARN] {mo_ta} loi voi client '{client}': {str(e).splitlines()[0][:160]}")
            if loi_vinh_vien(e):
                print("[LOI] Link bi go/rieng tu, khong thu them client nao.")
                break
    return None, None

def download_media(link, uu_tien_client=None):
    print(f"\n[INFO] Dang ket noi toi URL: {link}")
    download_url = youtube_extraction_url(link)
    common_opts = {
        'ffmpeg_location': r'C:\FFmpeg\bin' if __import__('os').path.exists(r'C:\FFmpeg\bin\ffmpeg.exe') else (__import__('os').path.join(__import__('os').environ.get('USERPROFILE', ''), 'FFmpeg', 'bin') if __import__('os').path.exists(__import__('os').path.join(__import__('os').environ.get('USERPROFILE', ''), 'FFmpeg', 'bin', 'ffmpeg.exe')) else None),
        'outtmpl': os.path.join(INPUT_DIR, '%(id)s.%(ext)s'),
        'quiet': False,
        'no_warnings': True,
        'restrictfilenames': True,
        'retries': 10,
        'fragment_retries': 10,
        'extractor_retries': 5,
    }
    subtitle_opts = {
        **common_opts,
        'skip_download': True,
        'writesubtitles': True,
        'writeautomaticsub': True,
        # English captions are usually the original track and are less likely
        # to be rate-limited than translated Vietnamese auto-captions.
        'subtitleslangs': ['en', 'vi'],
        'sleep_interval_subtitles': 2,
    }
    audio_opts = {
        **common_opts,
        'format': 'bestaudio/bestaudio*/best',
        'postprocessors': [{
            'key': 'FFmpegExtractAudio',
            'preferredcodec': 'mp3',
            'preferredquality': '192',
        }],
    }

    video_opts = {
        **common_opts,
        'format': mp4_format(MP4_MAX_HEIGHT),
        'merge_output_format': 'mp4',
        'outtmpl': os.path.join(MP4_DIR, mp4_output_template()),
        'windowsfilenames': True,
    }

    info = None
    video_key = canonical_url(download_url).removeprefix('youtube:')
    client = uu_tien_client

    if SAVE_MP4:
        print(f"[INFO] MP4: chon ban nguon toi da {MP4_MAX_HEIGHT}p neu co.")
        os.makedirs(MP4_DIR, exist_ok=True)
        _, client_mp4 = thu_tung_client(
            video_opts, download_url, "Tai video MP4",
            lambda ydl: ydl.download([download_url]), client)
        if client_mp4:
            print(f"[SUCCESS] Da luu video vao: {MP4_DIR}")
            if client_mp4 != 'default':
                # Cac client thay the chi tra ve mot format muxed 360p.
                print(f"[WARN] MP4 tai qua client '{client_mp4}' nen toi da chi 360p; "
                      "client 'default' moi co ban do phan giai cao.")
            client = client or client_mp4
        else:
            print("[WARN] Khong tai duoc MP4, van tiep tuc buoc boc bang.")

    # Chi thu dung client ma buoc metadata da chon. Cac client khac thuong bao
    # 'Requested format is not available' chu khong phai 'khong co phu de',
    # nen do them chi ton thoi gian ma khong doi duoc ket qua.
    try:
        with yt_dlp.YoutubeDL(opts_theo_client(subtitle_opts, client or 'default')) as ydl:
            info = ydl.extract_info(download_url, download=True)
    except Exception as e:
        print(f"[WARN] Tai phu de loi voi client '{client or 'default'}': "
              f"{str(e).splitlines()[0][:160]}")
        info = None

    sub_files = glob.glob(os.path.join(INPUT_DIR, f"{video_key}*.vtt")) + \
                glob.glob(os.path.join(INPUT_DIR, f"{video_key}*.srt"))
    for sub_file in sub_files:
        raw_text = clean_subtitle(sub_file)
        if raw_text:
            if not info:
                info, _ = thu_tung_client(
                    {'quiet': True, 'no_warnings': True, 'noplaylist': True},
                    download_url, "Lay tieu de",
                    lambda ydl: ydl.extract_info(download_url, download=False), client)
                info = info or {}
            title = sanitize_filename(info.get('title', video_key or 'Unknown_Title'))
            for sf in sub_files:
                try: os.remove(sf)
                except OSError: pass
            print(f"[SUCCESS] Da dung phu de: {os.path.basename(sub_file)}")
            return raw_text, None, title

    print("[INFO] Khong co phu de hop le, dang tai am thanh...")

    def tai_audio(ydl):
        thong_tin = ydl.extract_info(download_url, download=True)
        return thong_tin, os.path.splitext(ydl.prepare_filename(thong_tin))[0] + '.mp3'

    ket_qua, _ = thu_tung_client(audio_opts, download_url, "Tai am thanh",
                                 tai_audio, client)
    if not ket_qua:
        print("[ERROR] Da thu het cac client nhung khong tai duoc am thanh.")
        return None, None, None

    info, mp3_file = ket_qua
    title = sanitize_filename(info.get('title', 'Unknown_Title'))
    if SAVE_MP3 and os.path.exists(mp3_file):
        os.makedirs(MP3_DIR, exist_ok=True)
        saved_mp3 = os.path.join(MP3_DIR, os.path.basename(mp3_file))
        os.replace(mp3_file, saved_mp3)
        mp3_file = saved_mp3
        print(f"[SUCCESS] Da luu audio vao: {MP3_DIR}")
    print(f"[SUCCESS] Da tai am thanh: {os.path.basename(mp3_file)}")
    return None, mp3_file, title

def doc_raw_da_co(raw_md_path):
    """Doc lai ban Raw da luu (bo dong Reference dau file) de khoi boc bang lai."""
    if not os.path.exists(raw_md_path):
        return None
    try:
        with open(raw_md_path, 'r', encoding='utf-8') as f:
            noi_dung = f.read()
    except Exception:
        return None
    noi_dung = re.sub(r'^>[^\n]*Reference:.*?\n', '', noi_dung, count=1).strip()
    return noi_dung or None

def transcribe_raw(pool, file_path, title):
    prompt = """Bạn là chuyên gia bóc băng (transcribe) chuyên nghiệp. Hãy chuyển đổi toàn bộ lời thoại trong file này thành văn bản.
Yêu cầu BẮT BUỘC:
1. GIỮ NGUYÊN 100% NGÔN NGỮ GỐC của audio/video. Tuyệt đối không dịch thuật.
2. Chia thành các đoạn văn (paragraphs) ngắn gọn, hợp lý để dễ đọc trên ứng dụng Obsidian.
3. Không tóm tắt, không lược bỏ, không thêm thắt bất kỳ bình luận nào.
4. KHÔNG dùng gạch ngang dài (—, –, ―). Nếu cần, chỉ dùng dấu gạch ngang ngắn '-'.
5. KHÔNG dùng emoji, biểu tượng AI hoặc ký hiệu trang trí.
Trả về duy nhất nội dung thô, ở dạng Markdown thuần."""

    def boc_bang(client, model):
        # File da upload chi thuoc ve dung key da upload no -> doi key la upload lai.
        print(f"[PROCESSING] Dang Upload '{os.path.basename(file_path)}'...", end="", flush=True)
        uploaded_file = client.files.upload(file=file_path)
        while uploaded_file.state.name == "PROCESSING":
            print(".", end="", flush=True)
            time.sleep(2)
            uploaded_file = client.files.get(name=uploaded_file.name)
        print()
        try:
            response = client.models.generate_content(
                model=model, contents=[uploaded_file, prompt])
            return normalize_generated_text(response.text) if response.text else None
        finally:
            try: client.files.delete(name=uploaded_file.name)
            except Exception: pass

    return pool.chay(boc_bang, f"Boc bang '{title}'")

# ---------------------------------------------------------------- Refine theo do dai + chu de
NGUONG_DAI = 8000      # tu day: them "Dan y chi tiet"
NGUONG_RAT_DAI = 30000 # tren nguong nay: dan y theo tung phan/chuong, nhieu y hon

def muc_do_dai(raw_text):
    """1: duoi 8.000 ky tu (giu prompt cu); 2: 8.000 - 30.000; 3: tren 30.000."""
    n = len(raw_text or '')
    if n < NGUONG_DAI:
        return 1
    if n <= NGUONG_RAT_DAI:
        return 2
    return 3

def doc_topics(path=None, strict=False):
    """Doc data/html/topics.json; thieu/hong -> bo rong {"topics": [], "gan": {}}.
    strict=True: file CO TON TAI ma doc/parse loi thi raise ValueError (de ham
    ghi khong ghi de mat chu de khi sep sua tay lam hong JSON)."""
    path = path or TOPICS_FILE
    try:
        with open(path, 'r', encoding='utf-8') as f:
            data = json.load(f)
    except FileNotFoundError:
        data = {}
    except (OSError, ValueError) as e:
        if strict:
            raise ValueError(f"{path} khong doc duoc: {e}") from e
        data = {}
    if not isinstance(data, dict):
        data = {}
    data.setdefault('topics', [])
    data.setdefault('gan', {})
    return data

def danh_sach_chu_de_prompt(path=None):
    topics = sorted(doc_topics(path)['topics'], key=lambda t: t.get('order', 0))
    if not topics:
        return "(Chưa có chủ đề nào: hãy dùng dạng MOI: <Tên chủ đề mới>.)"
    return "\n".join(f"- {t.get('id')}: {t.get('ten', '')}" for t in topics)

def tao_prompt_refine(raw_text, danh_sach_chu_de=''):
    """Prompt Refine song ngu 4 phan; them chi dan theo do dai transcript (chi
    ap dung cho bai moi) va yeu cau dong cuoi CHU_DE de xep bai vao tab."""
    muc = muc_do_dai(raw_text)
    if muc == 1:
        vi_dan_y = en_dan_y = ''
        vi_bai_hoc = "(Dùng bullet points để liệt kê các kiến thức, giá trị hoặc bài học hay nhất)"
        vi_trich = "(Trích nguyên văn 1-3 câu nói truyền cảm hứng hoặc đắt giá nhất từ nội dung)"
        so_bh, so_td = 2, 3
    elif muc == 2:
        vi_dan_y = ("## 2. Dàn ý chi tiết\n"
                    "(Chia theo từng phần lớn của nội dung; mỗi phần có tiêu đề `###` và 3-5 ý bullet)\n\n")
        en_dan_y = "## 2. Detailed Outline\n(Translate the detailed outline into English, same `###` parts and bullets)\n\n"
        vi_bai_hoc = "(Dùng bullet points, 6-10 bài học, kiến thức hoặc giá trị hay nhất)"
        vi_trich = "(Trích nguyên văn 1-3 câu nói truyền cảm hứng hoặc đắt giá nhất từ nội dung)"
        so_bh, so_td = 3, 4
    else:
        vi_dan_y = ("## 2. Dàn ý chi tiết\n"
                    "(Dàn ý theo từng phần hoặc chương của nội dung; mỗi phần có tiêu đề `###` và 4-8 ý bullet, "
                    "giữ các ví dụ, số liệu cụ thể được nêu trong transcript)\n\n")
        en_dan_y = "## 2. Detailed Outline\n(Translate the detailed outline into English, same `###` parts, bullets, examples and figures)\n\n"
        vi_bai_hoc = "(Dùng bullet points, 10-15 bài học, kiến thức hoặc giá trị hay nhất)"
        vi_trich = "(Trích nguyên văn 3-5 câu nói truyền cảm hứng hoặc đắt giá nhất từ nội dung)"
        so_bh, so_td = 3, 4

    return f"""Bạn là biên tập viên chuyên nghiệp. Dựa vào bản Transcript dưới đây, hãy tinh luyện và chắt lọc nội dung cốt lõi. 
BẮT BUỘC trả về nội dung gồm 2 phần: PHẦN 1 (Tiếng Việt) và PHẦN 2 (Tiếng Anh). Trình bày theo đúng định dạng Markdown sau (không thay đổi cấu trúc):

# [Viết một Tiêu đề Tiếng Việt thật hấp dẫn]

## 1. Tóm tắt 3 câu
(Viết đúng 3 câu tóm tắt toàn bộ bối cảnh và ý chính)

{vi_dan_y}## {so_bh}. Bài học cốt lõi
{vi_bai_hoc}

## {so_td}. Trích dẫn hay nhất
{vi_trich}

***

# [English Title]

## 1. 3-Sentence Summary
(Translate the 3-sentence summary into English)

{en_dan_y}## {so_bh}. Core Lessons
(Translate the core lessons into English)

## {so_td}. Best Quotes
(Translate the best quotes into English)

LƯU Ý QUAN TRỌNG: 
- Bỏ qua các đoạn dạo đầu, chào hỏi, quảng cáo, kêu gọi like/share.
- Tuyệt đối KHÔNG tự ý sáng tạo hay ảo tưởng thêm thông tin ngoài transcript.
- Không dùng gạch ngang dài (—, –, ―); chỉ dùng dấu gạch ngang ngắn '-'.
- Không dùng emoji, biểu tượng AI hoặc ký hiệu trang trí.
- Phần Tiếng Anh theo đúng cấu trúc phần Tiếng Việt (cùng số mục, cùng các tiêu đề con).

PHÂN LOẠI CHỦ ĐỀ: sau phần Tiếng Anh, thêm đúng MỘT dòng cuối cùng theo mẫu
CHU_DE: <id>
trong đó <id> chọn trong danh sách chủ đề có sẵn dưới đây. Chỉ khi không chủ đề nào khớp mới viết
CHU_DE: MOI: <Tên chủ đề mới, tiếng Việt, ngắn gọn>
Danh sách chủ đề có sẵn (id: tên):
{danh_sach_chu_de}

Nội dung Transcript:
{raw_text}
"""

_MAU_CHU_DE = re.compile(r'^[\s>*_`\-+]*CHU_DE\s*[*_`]*\s*:\s*(.+?)[\s*_`]*$', re.IGNORECASE)
_MAU_FENCE = re.compile(r'^\s*(```|~~~)[\w-]*\s*$')

def tach_chu_de(text):
    """Cat dong `CHU_DE: ...` o CUOI ban Refine; tra (text_sach, chu_de|None).
    Chi xet khoi dong cuoi (bo qua dong trong, '***', khoi ``` bao quanh) de
    khong cat nham dong 'CHU_DE:' xuat hien trong than bai. Chap nhan tien to
    '- ', '* ', '> ', in dam/nghieng."""
    if not text:
        return text, None
    lines = text.split('\n')
    chu_de = None
    i = len(lines)
    fence_cuoi = False
    while i > 0:
        line = lines[i - 1]
        if not line.strip():
            i -= 1
            continue
        if _MAU_FENCE.match(line):
            fence_cuoi = not fence_cuoi
            i -= 1
            continue
        m = _MAU_CHU_DE.match(line)
        if m and chu_de is None:
            chu_de = m.group(1).strip().strip('`*_ ').strip() or None
            i -= 1
            continue
        break
    if chu_de is None:
        return text.rstrip(), None
    # Neu da bo qua mot fence dong ma fence mo nam ngay tren (khoi ``` chi chua
    # CHU_DE) thi fence_cuoi = False sau 2 lan dao; con le thi tra lai fence do.
    giu = lines[:i]
    if fence_cuoi:
        giu.append('```')
    return '\n'.join(giu).rstrip(), chu_de

def slug_chu_de(ten):
    s = re.sub(r'[^a-z0-9]+', '-', bo_dau(ten).lower()).strip('-')
    return s or 'chu-de'

def ghi_json_atomic(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + '.tmp'
    with open(tmp, 'w', encoding='utf-8', newline='\n') as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
        f.write('\n')
    os.replace(tmp, path)

def gan_chu_de(stt, chu_de, path=None):
    """Ghi gan STT -> chu de vao topics.json. `MOI: Ten` tao chu de moi (id =
    slug bo dau; trung slug/ten voi chu de co san thi dung lai). id la, khong
    khop ten nao -> [WARN], khong gan (bai nam o tab Chua phan loai).
    Tra ve id da gan hoac None."""
    path = path or TOPICS_FILE
    if stt is None or not chu_de:
        return None
    try:
        data = doc_topics(path, strict=True)
    except ValueError as e:
        print(f"[WARN] {e}; KHONG ghi topics.json (tranh mat chu de). Sua file roi chon [5] de dung lai.")
        return None
    topics = data['topics']
    theo_id = {t.get('id'): t for t in topics}
    theo_ten = {str(t.get('ten', '')).strip().lower(): t.get('id') for t in topics}
    gia_tri = chu_de.strip()
    m = re.match(r'^MOI\s*:\s*(.+)$', gia_tri, re.IGNORECASE)
    if m:
        ten = m.group(1).strip().strip('<>"\'').strip()
        if ten.lower() in theo_ten:
            tid = theo_ten[ten.lower()]
        else:
            goc = slug_chu_de(ten)
            tid, k = goc, 2
            # Slug trung id da co nhung khac ten -> them hau to, khong gop nham.
            while tid in theo_id:
                tid = f"{goc}-{k}"
                k += 1
            if tid not in theo_id:
                order = max([t.get('order', 0) for t in topics] or [0]) + 1
                topics.append({'id': tid, 'ten': ten, 'order': order})
                print(f"[+] Tao chu de moi cho audio2md.html: {tid} ({ten})")
    elif gia_tri in theo_id:
        tid = gia_tri
    elif gia_tri.lower() in theo_ten:
        tid = theo_ten[gia_tri.lower()]
    else:
        print(f"[WARN] CHU_DE '{gia_tri}' khong co trong topics.json; bai {stt:03d} de o tab Chua phan loai.")
        return None
    data['gan'][f"{int(stt):03d}"] = tid
    ghi_json_atomic(path, data)
    return tid

def dung_html(root=None, exe=None):
    """Dung lai audio2md.html bang bin/audio2md-html.exe. Thieu exe hoac loi chi
    in [WARN]: khong lam hong pipeline md. Tra True khi dung xong khong canh bao."""
    root = root or BASE_DIR
    exe = exe or HTML_EXE
    if not os.path.exists(exe):
        print(f"[WARN] Khong thay {exe}; bo qua dung audio2md.html.")
        return False
    try:
        kq = subprocess.run([exe, 'build', '--root', root], capture_output=True,
                            text=True, encoding='utf-8', errors='replace', timeout=300)
    except Exception as e:
        print(f"[WARN] Khong chay duoc audio2md-html: {e}")
        return False
    if kq.stdout.strip():
        print(f"[HTML] {kq.stdout.strip()}")
    if kq.returncode != 0:
        loi = '\n'.join(kq.stderr.strip().splitlines()[-10:])
        print(f"[WARN] audio2md-html tra ma {kq.returncode}:\n{loi}")
        return False
    return True

def refine_content(pool, raw_text, original_title, file_title, reference_str, item_overwrite=False):
    """Tra (co_refine, chu_de). chu_de lay tu dong CHU_DE cuoi ban Refine (da cat
    khoi file md); None khi bo qua (da co Refine) hoac Gemini khong ghi."""
    refine_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_refine.md")
    
    if not item_overwrite and os.path.exists(refine_md_path):
        print(f"[SKIP] Da ton tai ban Refine: {refine_md_path}")
        return True, None
        
    prompt = tao_prompt_refine(raw_text, danh_sach_chu_de_prompt())
    
    def tinh_luyen(client, model):
        response = client.models.generate_content(model=model, contents=prompt)
        return normalize_generated_text(response.text) if response.text else None

    refined_text = pool.chay(tinh_luyen, f"Refine '{file_title}'")
    refined_text, chu_de = tach_chu_de(refined_text)
    if refined_text:
        final_output = f"{refined_text}\n\n***\n**Reference:** {reference_str}"
        with open(refine_md_path, 'w', encoding='utf-8') as f:
            f.write(final_output)
        print(f"[SUCCESS] Da luu ban Refine song ngu: {file_title}_refine.md")
        return True, chu_de

    print(f"[WARN] Khong tao duoc ban Refine cho '{file_title}'.")
    return False, None

def main():
    if len(sys.argv) < 2:
        print("[ERROR] Thieu file danh sach input.")
        return
        
    temp_list_path = sys.argv[1]
    if not os.path.exists(temp_list_path):
        return
    
    if not os.path.exists(OUTPUT_DIR):
        os.makedirs(OUTPUT_DIR, exist_ok=True)
        
    try:
        pool = GeminiPool()
    except RuntimeError as e:
        print(f"[ERROR] {e}")
        sys.exit(1)
    
    with open(temp_list_path, 'r', encoding='utf-8') as f:
        items = [line.strip() for line in f.readlines() if line.strip()]

    md_file = os.path.join(INPUT_DIR, 'build-audio2md.md')
    stt_max, stt_theo_url = doc_stt_hien_co(md_file)

    for item in items:
        stt_gan = None
        raw_text = None
        target_audio = None
        file_title = "Unknown"
        original_title = "Unknown"
        is_temp = False
        reference_str = "" 
        item_overwrite = FORCE_OVERWRITE
        
        print(f"\n[INFO] Bat dau xu ly: {item}")
        if is_url(item):
            reference_str = item 
            print("[INFO] Dang kiem tra thong tin tieu de...")
            metadata_opts = {
                'quiet': True,
                'no_warnings': True,
                'noplaylist': True,
            }
            metadata_url = youtube_extraction_url(item)
            info, client_metadata = thu_tung_client(
                metadata_opts, metadata_url, "Lay thong tin link",
                lambda ydl: ydl.extract_info(metadata_url, download=False))
            if info:
                original_title = info.get('title', 'Unknown_Title')
            else:
                # Khong client nao lay duoc metadata. Van thu buoc tai media:
                # mot so client khong cho xem thong tin nhung van cho tai.
                print("[LOI] Khong lay duoc thong tin link qua bat ky client nao.")
                original_title = canonical_url(item).removeprefix('youtube:') or 'Unknown_Title'

            # Gan STT truoc khi dat ten file, de tien to NNN khop dung dong
            # trong build-audio2md.md (dong da co thi giu nguyen STT cu).
            target_key = canonical_url(item)
            if target_key in stt_theo_url:
                stt_gan = stt_theo_url[target_key]
            else:
                stt_max += 1
                stt_gan = stt_max
                stt_theo_url[target_key] = stt_gan
            # raw_text chua co o day; neu la link mang xa hoi khong co caption
            # rieng thi tam dung nguyen tieu de, se tinh lai chuan hon sau khi
            # download_media() tra ve noi dung phu de (xem phia duoi).
            file_title = f"{stt_gan:03d}_{sanitize_filename(ten_dai_dien(item, original_title))}"

            raw_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_raw.md")
            refine_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_refine.md")

            if not item_overwrite and (os.path.exists(raw_md_path) or os.path.exists(refine_md_path)):
                ans = input(f"[?] File MD cua '{file_title}' da ton tai. Ban co muon ghi de khong? (Y/N): ")
                if ans.strip().lower() != 'y':
                    print(f"[SKIP] Bo qua link: {item}")
                    continue
                item_overwrite = True

            raw_text, target_audio, _ = download_media(item, client_metadata)
            if raw_text is None and target_audio is None:
                so_client = len(danh_sach_client(youtube_extraction_url(item)))
                print(f"[BO QUA] Tai that bai, khong tong hop vao build-audio2md.md: {item}")
                ghi_loi_md(item, f"Tai that bai (da thu {so_client} client)")
                continue
            is_temp = True
            # download_media() da tra ve noi dung phu de (neu co); tinh lai
            # ten dai dien mot lan nua phong khi lan dau khong co raw_text
            # de lam fallback (reel mang xa hoi khong caption rieng).
            file_title = f"{stt_gan:03d}_{sanitize_filename(ten_dai_dien(item, original_title, raw_text))}"

        else:
            target_audio = item
            original_title = local_media_title(item)
            is_temp = False
            reference_str = os.path.basename(item) 
            # File cuc bo cung duoc gan STT/NNN nhu link, khoa = ten file goc.
            # Dong da co trong bang thi giu STT va ten file dang tro toi (vd
            # `vo cuc- am duong` khong co tien to NNN) de khong sinh file moi.
            target_key = khoa_item(reference_str)
            if target_key in stt_theo_url:
                stt_gan = stt_theo_url[target_key]
            else:
                stt_max += 1
                stt_gan = stt_max
                stt_theo_url[target_key] = stt_gan
            file_title = (ten_file_trong_bang(md_file, target_key)
                          or f"{stt_gan:03d}_{original_title}")
            
            raw_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_raw.md")
            refine_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_refine.md")
            
            if not item_overwrite and (os.path.exists(raw_md_path) or os.path.exists(refine_md_path)):
                ans = input(f"[?] File MD cua '{file_title}' da ton tai. Ban co muon ghi de khong? (Y/N): ")
                if ans.strip().lower() != 'y':
                    print(f"[SKIP] Bo qua file: {item}")
                    continue
                item_overwrite = True
            
        raw_md_path = os.path.join(OUTPUT_DIR, f"{file_title}_raw.md")
        
        if raw_text:
            raw_text_content = f"> **Reference:** {reference_str}\n\n{normalize_generated_text(raw_text)}"
            with open(raw_md_path, 'w', encoding='utf-8') as f:
                f.write(raw_text_content)
            print(f"[SUCCESS] Da luu ban Nguyen Tac (Raw): {file_title}_raw.md")
            
        elif target_audio and os.path.exists(target_audio):
            # Chi tai su dung ban Raw cu khi nguoi dung KHONG yeu cau ghi de.
            raw_text = None if item_overwrite else doc_raw_da_co(raw_md_path)
            if raw_text:
                print(f"[TIET KIEM] Da co ban Raw -> bo qua boc bang lai: {file_title}_raw.md")
            else:
                raw_text = transcribe_raw(pool, target_audio, file_title)
                if raw_text:
                    raw_text_content = f"> **Reference:** {reference_str}\n\n{normalize_generated_text(raw_text)}"
                    with open(raw_md_path, 'w', encoding='utf-8') as f:
                        f.write(raw_text_content)
                    print(f"[SUCCESS] Da luu ban Nguyen Tac (Raw): {file_title}_raw.md")

            if is_temp and not SAVE_MP3 and os.path.exists(target_audio):
                os.remove(target_audio)
                print(f"[CLEANUP] Da xoa file tam: {target_audio}")
                
        if not raw_text:
            # Keep the failed URL in the list so it can be retried later.
            print(f"[BO QUA] Khong tao duoc noi dung: {item}")
            if is_url(item):
                ghi_loi_md(item, "Khong tao duoc noi dung")
            continue

        co_refine, chu_de = refine_content(pool, raw_text, original_title, file_title,
                                           reference_str, item_overwrite)

        # Chi ghi vao bang khi da thuc su co file. Ghi o day (thay vi truoc khi
        # tai) de wikilink khop dung ten file cuoi cung do download_media tra ve.
        # File cuc bo: cot Link ghi ten file goc (reference_str).
        update_md_table(item if is_url(item) else reference_str, original_title,
                        f"{file_title}_raw",
                        f"{file_title}_refine" if co_refine else None,
                        stt_moi=stt_gan)
        if chu_de:
            gan_chu_de(stt_gan, chu_de)

    pool.tong_ket()
    # audio2md.html tu cap nhat (bai moi vao dung tab chu de); loi chi [WARN].
    dung_html()

if __name__ == "__main__":
    main()
