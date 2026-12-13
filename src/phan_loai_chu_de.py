# -*- coding: utf-8 -*-
"""Phan loai mot lan cac bai cu cua audio2md vao chu de (tab cua audio2md.html).

Doc bang data/input/build-audio2md.md, moi bai lay tieu de + muc "Tom tat 3 cau"
cua ban Refine (thieu Refine thi lay doan dau ban Raw), gui Gemini theo lo
(~20 bai/lo, qua GeminiPool). Lo sau nhan danh sach chu de da co tu cac lo
truoc de dung lai, chi tao chu de moi khi khong khop. Ket qua ghi vao
data/html/topics.draft.json kem thong ke so bai moi chu de, roi DUNG LAI:
sep duyet, sua tay neu can, roi doi ten thanh data/html/topics.json va chay
audio2md.bat [5] (hoac bin\\audio2md-html.exe build --root . --strict).

Dung:
    python src/phan_loai_chu_de.py --dry-run        in so lo va prompt lo dau, khong goi API
    python src/phan_loai_chu_de.py [--lo 20]        goi Gemini that, ghi topics.draft.json
    python src/phan_loai_chu_de.py --ten-ngan       Gemini viet TEN NGAN (5-15 ky tu) cho bai chua co trong
                                                    topics.json["ten_ngan"] (ten subtab audio2md.html)
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main_audio2md as m  # noqa: E402

BANG = os.path.join(m.INPUT_DIR, 'build-audio2md.md')
DRAFT_FILE = os.path.join(m.BASE_DIR, 'data', 'html', 'topics.draft.json')
LO_MAC_DINH = 20
_WIKILINK = re.compile(r'\[\[(.*)\]\]')


def doc_bai(bang=BANG, output_dir=None):
    """[{stt, tieu_de, tom_tat}] theo STT tang dan."""
    output_dir = output_dir or m.OUTPUT_DIR
    bai = []
    with open(bang, 'r', encoding='utf-8') as f:
        for line in f:
            parts = line.rstrip('\r\n').split('|')
            if len(parts) < 9 or not parts[1].strip().isdigit():
                continue
            stt = int(parts[1].strip())
            tieu_de = parts[3].strip()
            tom_tat = ''
            for col in (6, 5):  # uu tien Refine, thieu thi Raw
                k = _WIKILINK.search(parts[col])
                if not k:
                    continue
                path = os.path.join(output_dir, k.group(1).split('|')[0].strip() + '.md')
                if os.path.exists(path):
                    with open(path, 'r', encoding='utf-8') as g:
                        tom_tat = tom_tat_tu_md(g.read(), refine=(col == 6))
                if tom_tat:
                    break
            bai.append({'stt': stt, 'tieu_de': tieu_de, 'tom_tat': tom_tat})
    bai.sort(key=lambda b: b['stt'])
    return bai


def tom_tat_tu_md(text, refine=True, gioi_han=600):
    """Refine: doan duoi '## 1. Tom tat 3 cau'; Raw: vai cau dau (bo dong Reference)."""
    text = text.replace('\r\n', '\n')
    if refine:
        # muc "Tom tat" (ban moi "## 1. Tom tat 3 cau", ban cu "## 2. Tom tat 3 cau"), tieng Viet truoc
        k = (re.search(r'^#+[^\n]*Tóm tắt[^\n]*\n(.*?)(?=^#|\Z)', text, re.M | re.S | re.I)
             or re.search(r'^#+[^\n]*Summary[^\n]*\n(.*?)(?=^#|\Z)', text, re.M | re.S | re.I))
        if k:
            return ' '.join(k.group(1).split())[:gioi_han]
    text = re.sub(r'^>[^\n]*Reference:[^\n]*\n', '', text)
    return ' '.join(text.split())[:gioi_han]


def chia_lo(bai, co_lo=LO_MAC_DINH):
    return [bai[i:i + co_lo] for i in range(0, len(bai), co_lo)]


def tao_prompt(lo, topics):
    ds_chu_de = '\n'.join(f'- {t["id"]}: {t["ten"]}' for t in topics) or '(chưa có, hãy đề xuất)'
    ds_bai = '\n'.join(f'{b["stt"]:03d} | {b["tieu_de"]} | {b["tom_tat"]}' for b in lo)
    return f"""Bạn xếp các bài (bản tóm tắt video/audio) vào CHỦ ĐỀ để làm các tab của một trang đọc.
Yêu cầu:
1. Ưu tiên dùng chủ đề đã có trong danh sách dưới. Chỉ tạo chủ đề mới khi không chủ đề nào khớp.
2. Cả bộ (khoảng 120 bài) nên có 6-12 chủ đề; tên chủ đề tiếng Việt có dấu, ngắn (2-5 từ); id là slug ASCII không dấu, chữ thường, nối bằng gạch ngang.
3. Mỗi bài gán đúng một chủ đề.
4. Chỉ trả về JSON hợp lệ, không giải thích, theo mẫu:
{{"topics": [{{"id": "ai-cong-cu", "ten": "AI và công cụ"}}], "gan": {{"001": "ai-cong-cu"}}}}
trong đó "topics" chỉ liệt kê chủ đề MỚI tạo ở lô này (không lặp lại chủ đề đã có), "gan" phủ mọi bài trong lô.

Chủ đề đã có (id: tên):
{ds_chu_de}

Các bài trong lô (STT | tiêu đề | tóm tắt):
{ds_bai}
"""


TEN_NGAN_MIN, TEN_NGAN_MAX = 5, 15


def tao_prompt_ten_ngan(lo):
    """Prompt viet TEN NGAN cho subtab. Tieu de goc cua Facebook/Instagram hay dinh so
    luot xem, reaction, hashtag, ten kenh: tat ca phai bo."""
    ds = '\n'.join(f'{b["stt"]:03d} | {b["tieu_de"]} | {b["tom_tat"][:200]}' for b in lo)
    return f"""Bạn đặt TÊN NGẮN cho từng bài để hiện trên thanh subtab của một trang đọc.
Quy tắc bắt buộc:
1. Mỗi tên dài từ {TEN_NGAN_MIN} đến {TEN_NGAN_MAX} ký tự (tính cả dấu cách và dấu tiếng Việt). Không được vượt {TEN_NGAN_MAX}.
2. Chỉ giữ ý chính của bài (chủ thể hoặc hành động chính), tiếng Việt có dấu, hoặc tên riêng gốc (Deep Work, HSK2).
3. BỎ HẾT phần thừa: số lượt xem, reactions, "views", "·", hashtag (#...), tên kênh sau dấu "-" hoặc "|", emoji, dấu câu cuối, từ đệm (cách, làm sao, như thế nào, hướng dẫn...).
4. Hai bài khác nhau không được trùng tên; nếu tiêu đề giống nhau thì phân biệt bằng một từ khóa.
5. Chỉ trả về JSON hợp lệ, không giải thích: {{"ten_ngan": {{"083": "Chum Kiu", "085": "Bơm hydram"}}}}, phủ mọi bài trong lô.

Các bài (STT | tiêu đề gốc | tóm tắt):
{ds}
"""


def hop_le_ten_ngan(t):
    return isinstance(t, str) and TEN_NGAN_MIN <= len(t.strip()) <= TEN_NGAN_MAX


def chay_ten_ngan(bai, co_lo=40):
    """Goi Gemini viet ten ngan cho bai chua co; ghi thang vao topics.json (giu nguyen phan con lai)."""
    from gemini_pool import GeminiPool
    data = m.doc_topics(strict=True)
    ten = data.setdefault('ten_ngan', {})
    can = [b for b in bai if f'{b["stt"]:03d}' not in ten]
    print(f'[INFO] {len(can)} bai can ten ngan.')
    if not can:
        return 0
    pool = GeminiPool()
    for i, lo in enumerate(chia_lo(can, co_lo), 1):
        prompt = tao_prompt_ten_ngan(lo)

        def goi(client, model, prompt=prompt):
            return client.models.generate_content(model=model, contents=prompt).text

        try:
            kq = doc_json_tra_ve(pool.chay(goi, f'Ten ngan lo {i}')).get('ten_ngan') or {}
        except ValueError as e:
            print(f'[WARN] Lo {i}: JSON loi ({e}).')
            continue
        for k, t in kq.items():
            key = f'{int(str(k).strip()):03d}'
            if hop_le_ten_ngan(t):
                ten[key] = t.strip()
            else:
                print(f'[WARN] STT {key}: ten {t!r} ngoai {TEN_NGAN_MIN}-{TEN_NGAN_MAX} ky tu, bo qua.')
    pool.tong_ket()
    m.ghi_json_atomic(m.TOPICS_FILE, data)
    print(f'[OK] topics.json: {len(ten)} ten ngan. Chay audio2md.bat [5] de dung lai trang.')
    return 0


def doc_json_tra_ve(text):
    text = (text or '').strip()
    text = re.sub(r'^```(?:json)?\s*|\s*```$', '', text, flags=re.I)
    a, b = text.find('{'), text.rfind('}')
    if a < 0 or b < a:
        raise ValueError('khong thay JSON trong tra loi')
    return json.loads(text[a:b + 1])


def gop_ket_qua(draft, ket_qua, lo):
    """Gop JSON cua mot lo vao draft; tra danh sach canh bao."""
    canh_bao = []
    co = {t['id'] for t in draft['topics']}
    for t in ket_qua.get('topics') or []:
        tid = m.slug_chu_de(str(t.get('id') or t.get('ten') or ''))
        if tid in co:
            continue
        draft['topics'].append({'id': tid, 'ten': str(t.get('ten') or tid).strip(), 'order': len(draft['topics']) + 1})
        co.add(tid)
    stt_lo = {f'{b["stt"]:03d}' for b in lo}
    for k, tid in (ket_qua.get('gan') or {}).items():
        try:
            key = f'{int(str(k).strip()):03d}'
        except ValueError:
            canh_bao.append(f'khoa gan la: {k!r}')
            continue
        if key not in stt_lo:
            canh_bao.append(f'STT {key} khong thuoc lo')
            continue
        if tid not in co:
            canh_bao.append(f'STT {key}: chu de {tid!r} khong co')
            continue
        draft['gan'][key] = tid
    for key in sorted(stt_lo - set(draft['gan'])):
        canh_bao.append(f'STT {key} chua duoc gan')
    return canh_bao


def thong_ke(draft):
    dem = {t['id']: 0 for t in draft['topics']}
    for tid in draft['gan'].values():
        dem[tid] = dem.get(tid, 0) + 1
    return dem


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding='utf-8', errors='replace')
    except (AttributeError, ValueError):
        pass
    dry = '--dry-run' in argv
    co_lo = LO_MAC_DINH
    if '--lo' in argv:
        co_lo = max(1, int(argv[argv.index('--lo') + 1]))
    bai = doc_bai()
    if '--ten-ngan' in argv:
        if dry:
            print(tao_prompt_ten_ngan(bai[:3]))
            return 0
        return chay_ten_ngan(bai)
    cac_lo = chia_lo(bai, co_lo)
    print(f'[INFO] {len(bai)} bai, {len(cac_lo)} lo (~{co_lo} bai/lo).')
    if dry:
        p = tao_prompt(cac_lo[0], []) if cac_lo else ''
        print('[DRY-RUN] Prompt lo 1 (lo sau them danh sach chu de da co):')
        print(p)
        thieu = [f'{b["stt"]:03d}' for b in bai if not b['tom_tat']]
        print(f'[DRY-RUN] Do dai prompt lo 1: {len(p)} ky tu; bai khong co tom tat: {", ".join(thieu) or "khong"}.')
        print('[DRY-RUN] Khong goi API, khong ghi file.')
        return 0

    from gemini_pool import GeminiPool
    pool = GeminiPool()
    draft = {'topics': [], 'gan': {}}
    for i, lo in enumerate(cac_lo, 1):
        prompt = tao_prompt(lo, draft['topics'])

        def goi(client, model, prompt=prompt):
            r = client.models.generate_content(model=model, contents=prompt)
            return r.text

        text = pool.chay(goi, f'Phan loai lo {i}/{len(cac_lo)}')
        try:
            ket_qua = doc_json_tra_ve(text)
        except ValueError as e:
            print(f'[WARN] Lo {i}: JSON loi ({e}); cac bai lo nay de Chua phan loai.')
            continue
        for w in gop_ket_qua(draft, ket_qua, lo):
            print(f'[WARN] Lo {i}: {w}')
    pool.tong_ket()
    m.ghi_json_atomic(DRAFT_FILE, draft)
    print(f'\n[OK] Da ghi {DRAFT_FILE}')
    ten = {t['id']: t['ten'] for t in draft['topics']}
    for tid, n in sorted(thong_ke(draft).items(), key=lambda x: -x[1]):
        print(f'  {n:4d}  {tid}  ({ten.get(tid, "?")})')
    print(f'  chua gan: {len(bai) - len(draft["gan"])}')
    print('[DUNG] Sep duyet/sua topics.draft.json, roi doi ten thanh topics.json va chay audio2md.bat [5].')
    return 0


if __name__ == '__main__':
    sys.exit(main())
