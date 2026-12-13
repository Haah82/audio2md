"""Unit tests for the current command-line Audio2MD implementation.

The earlier suite targeted a removed Tk/pipeline application. These tests cover
the active modules used by ``audio2md.bat`` without network or Gemini.
"""
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'src'))
import chon_video_kenh as chooser
import main_audio2md as app
import phan_loai_chu_de as plcd

REPO = Path(__file__).resolve().parents[1]
REAL_EXE = REPO / 'bin' / 'audio2md-html.exe'


class UrlAndConfigTests(unittest.TestCase):
    def test_canonical_youtube_variants_match(self):
        expected = 'youtube:abc123'
        for url in ('https://youtu.be/abc123?si=tracking', 'https://www.youtube.com/watch?v=abc123&utm_source=x', 'https://m.youtube.com/shorts/abc123'):
            self.assertEqual(app.canonical_url(url), expected)

    def test_canonical_facebook_removes_trackers(self):
        self.assertEqual(app.canonical_url('https://www.facebook.com/reel/123?fbclid=abc&utm_source=x'), 'https://facebook.com/reel/123')

    def test_save_flags_are_opt_in(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertFalse(app.env_yes('SAVE_MP4', 'save-mp4'))
        with patch.dict(os.environ, {'SAVE_MP4': 'yes'}, clear=True):
            self.assertTrue(app.env_yes('SAVE_MP4', 'save-mp4'))
        with patch.dict(os.environ, {'SAVE_MP4': 'Y'}, clear=True):
            self.assertFalse(app.env_yes('SAVE_MP4', 'save-mp4'))

    def test_facebook_uses_one_client_youtube_has_fallbacks(self):
        self.assertEqual(app.danh_sach_client('https://www.facebook.com/reel/123'), ('default',))
        self.assertEqual(app.danh_sach_client('https://youtu.be/abc'), app.YOUTUBE_CLIENT_FALLBACKS)

    def test_youtube_client_options_only_apply_to_youtube_clients(self):
        self.assertNotIn('extractor_args', app.opts_theo_client({}, 'default'))
        self.assertEqual(app.opts_theo_client({}, 'android')['extractor_args'], {'youtube': {'player_client': ['android']}})

    def test_mp4_selector_allows_portrait_at_the_selected_quality(self):
        selector = app.mp4_format('1080')
        self.assertIn('height<=1080', selector)
        self.assertIn('width<=1080', selector)

    def test_menu_four_mp4_title_template_is_limited_before_download(self):
        self.assertEqual(app.mp4_output_template(), '%(title).150B.%(ext)s')


class InputAndMarkdownTests(unittest.TestCase):
    def test_subtitle_cleaner_removes_timing_and_repeated_overlap(self):
        with tempfile.TemporaryDirectory() as folder:
            subtitle = Path(folder) / 'sample.vtt'
            subtitle.write_text('WEBVTT\n\n00:00.000 --> 00:02.000\nHello.\n\n00:01.000 --> 00:03.000\nHello.\nWorld!\n', encoding='utf-8')
            self.assertEqual(app.clean_subtitle(subtitle), 'Hello.\n\nWorld!')

    def test_update_table_updates_existing_and_adds_new_row(self):
        with tempfile.TemporaryDirectory() as folder:
            input_dir = Path(folder) / 'data' / 'input'
            input_dir.mkdir(parents=True)
            table = input_dir / 'build-audio2md.md'
            table.write_text('| STT | Link | Tên file - tiêu đề | Thời gian | Raw | Refine | Status |\n|---|---|---|---|---|---|---|\n| 1 | https://youtu.be/known | Old | old | | | Pending |\n', encoding='utf-8')
            with patch.object(app, 'INPUT_DIR', str(input_dir)):
                app.update_md_table('https://www.youtube.com/watch?v=known', 'Known|title', 'known_raw', 'known_refine')
                app.update_md_table('https://www.facebook.com/reel/new', 'New title', 'new_raw', None)
            result = table.read_text(encoding='utf-8')
            self.assertIn('Known-title', result)
            self.assertIn('[[known_refine]]', result)
            self.assertIn('| 2 | https://www.facebook.com/reel/new | New title |', result)
            self.assertIn('[[new_raw]]', result)
            self.assertIn('Raw only', result)


class MenuFourTests(unittest.TestCase):
    def test_multiple_links_preserve_order_and_deduplicate(self):
        urls = chooser.tach_link('https://www.facebook.com/reel/1?fbclid=a, https://www.facebook.com/reel/1; https://www.facebook.com/share/r/2/')
        self.assertEqual(urls, ['https://www.facebook.com/reel/1?fbclid=a', 'https://www.facebook.com/share/r/2/'])

    def test_facebook_is_not_channel_and_youtube_channel_is(self):
        self.assertFalse(chooser.la_link_kenh('https://www.facebook.com/share/v/1abc/'))
        self.assertTrue(chooser.la_link_kenh('https://www.youtube.com/@example/videos'))
        self.assertFalse(chooser.la_link_kenh('https://www.youtube.com/watch?v=abc&list=xyz'))

    def test_selection_supports_single_list_and_range(self):
        self.assertEqual(chooser.phan_tich_lua_chon('1, 3-5; 8', 8), [1, 3, 4, 5, 8])
        self.assertIsNone(chooser.phan_tich_lua_chon('abc', 8))


# ---------------------------------------------------------------- audio2md.html (13/12/2026)
class ChuDeTests(unittest.TestCase):
    def test_tach_chu_de_cat_dong_cuoi(self):
        text, cd = app.tach_chu_de('# T\n\n## 1. Tóm tắt\nabc\n\nCHU_DE: ai-cong-cu\n')
        self.assertEqual(cd, 'ai-cong-cu')
        self.assertNotIn('CHU_DE', text)
        self.assertTrue(text.endswith('abc'))
        self.assertEqual(app.tach_chu_de('x\n**CHU_DE:** `MOI: Sức khỏe`')[1], 'MOI: Sức khỏe')
        self.assertEqual(app.tach_chu_de('khong co dong chu de'), ('khong co dong chu de', None))
        self.assertEqual(app.tach_chu_de(None), (None, None))

    def _topics(self, folder):
        path = Path(folder) / 'topics.json'
        path.write_text(json.dumps({'topics': [{'id': 'ai', 'ten': 'AI & công cụ', 'order': 1}], 'gan': {'001': 'ai'}}, ensure_ascii=False), encoding='utf-8')
        return str(path)

    def test_gan_chu_de_co_san_theo_id_va_ten(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self._topics(folder)
            self.assertEqual(app.gan_chu_de(7, 'ai', path), 'ai')
            self.assertEqual(app.gan_chu_de(8, 'ai & CÔNG CỤ', path), 'ai')
            data = json.loads(Path(path).read_text(encoding='utf-8'))
            self.assertEqual(data['gan'], {'001': 'ai', '007': 'ai', '008': 'ai'})
            self.assertEqual(len(data['topics']), 1)

    def test_gan_chu_de_moi_tao_chu_de(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self._topics(folder)
            with redirect_stdout(io.StringIO()):
                self.assertEqual(app.gan_chu_de(9, 'MOI: Sức khỏe & Đời sống', path), 'suc-khoe-doi-song')
                # MOI trung ten chu de co san -> dung lai, khong tao them
                self.assertEqual(app.gan_chu_de(10, 'MOI: AI & công cụ', path), 'ai')
            data = json.loads(Path(path).read_text(encoding='utf-8'))
            self.assertEqual([t['id'] for t in data['topics']], ['ai', 'suc-khoe-doi-song'])
            self.assertEqual(data['topics'][1], {'id': 'suc-khoe-doi-song', 'ten': 'Sức khỏe & Đời sống', 'order': 2})
            self.assertEqual(data['gan']['009'], 'suc-khoe-doi-song')

    def test_gan_chu_de_la_khong_ghi(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self._topics(folder)
            truoc = Path(path).read_text(encoding='utf-8')
            with redirect_stdout(io.StringIO()) as out:
                self.assertIsNone(app.gan_chu_de(11, 'khong-ton-tai', path))
            self.assertIn('[WARN]', out.getvalue())
            self.assertEqual(Path(path).read_text(encoding='utf-8'), truoc)
            self.assertIsNone(app.gan_chu_de(11, None, path))

    def test_tach_chu_de_chi_dong_cuoi_va_cac_dang(self):
        # Gach dau dong
        text, cd = app.tach_chu_de('abc\n- CHU_DE: ai')
        self.assertEqual((text, cd), ('abc', 'ai'))
        # Khoi ``` chi chua CHU_DE -> bo ca khoi, khong de lai fence rong
        text, cd = app.tach_chu_de('abc\n\n```\nCHU_DE: ai\n```\n')
        self.assertEqual((text, cd), ('abc', 'ai'))
        # CHU_DE sau mot khoi code that -> giu nguyen fence dong cua khoi code
        text, cd = app.tach_chu_de('```\ncode\n```\nCHU_DE: ai')
        self.assertEqual((text, cd), ('```\ncode\n```', 'ai'))
        # CHU_DE o giua bai khong bi cat
        goc = 'CHU_DE: day la noi dung that\nabc'
        self.assertEqual(app.tach_chu_de(goc), (goc, None))

    def test_gan_chu_de_topics_hong_khong_ghi_de(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'topics.json'
            path.write_text('{"topics": [ {"id": "ai"', encoding='utf-8')
            truoc = path.read_text(encoding='utf-8')
            with redirect_stdout(io.StringIO()) as out:
                self.assertIsNone(app.gan_chu_de(12, 'MOI: Moi', str(path)))
            self.assertIn('[WARN]', out.getvalue())
            self.assertEqual(path.read_text(encoding='utf-8'), truoc)
            # File chua ton tai thi van tao moi binh thuong
            moi = Path(folder) / 'moi.json'
            with redirect_stdout(io.StringIO()):
                self.assertEqual(app.gan_chu_de(1, 'MOI: AI', str(moi)), 'ai')

    def test_gan_chu_de_moi_trung_slug_khac_ten(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self._topics(folder)  # co id 'ai', ten 'AI & công cụ'
            with redirect_stdout(io.StringIO()):
                self.assertEqual(app.gan_chu_de(13, 'MOI: AI', path), 'ai-2')
            data = json.loads(Path(path).read_text(encoding='utf-8'))
            self.assertEqual([t['id'] for t in data['topics']], ['ai', 'ai-2'])

    def test_prompt_theo_3_muc_do_dai(self):
        ngan, vua, dai = 'a' * 7999, 'a' * 8000, 'a' * 30001
        self.assertEqual([app.muc_do_dai(x) for x in (ngan, vua, 'a' * 30000, dai)], [1, 2, 2, 3])
        p1 = app.tao_prompt_refine(ngan, '- ai: AI')
        self.assertNotIn('Dàn ý', p1)
        self.assertIn('## 2. Bài học cốt lõi', p1)
        self.assertIn('## 3. Trích dẫn hay nhất', p1)
        self.assertIn('## 3. Best Quotes', p1)
        p2 = app.tao_prompt_refine(vua, '- ai: AI')
        self.assertIn('## 2. Dàn ý chi tiết', p2)
        self.assertIn('3-5 ý', p2)
        self.assertIn('6-10', p2)
        self.assertIn('## 3. Bài học cốt lõi', p2)
        self.assertIn('## 2. Detailed Outline', p2)
        p3 = app.tao_prompt_refine(dai, '- ai: AI')
        self.assertIn('4-8 ý', p3)
        self.assertIn('10-15', p3)
        self.assertIn('3-5 câu', p3)
        for p in (p1, p2, p3):
            self.assertIn('PHẦN 2 (Tiếng Anh)', p)
            self.assertIn('CHU_DE: MOI:', p)
            self.assertIn('- ai: AI', p)
            self.assertTrue(p.rstrip().endswith('a'))  # transcript o cuoi

    def test_dung_html_thieu_exe_chi_warn(self):
        with tempfile.TemporaryDirectory() as folder:
            with redirect_stdout(io.StringIO()) as out:
                self.assertFalse(app.dung_html(folder, os.path.join(folder, 'khong-co.exe')))
            self.assertIn('[WARN]', out.getvalue())


class FakePool:
    """GeminiPool gia: tra noi dung dung san theo mo ta cong viec, khong goi mang."""
    def __init__(self, refines, raw='Lời nói gốc của bài.'):
        self.refines = list(refines)
        self.raw = raw
        self.goi = []

    def chay(self, cong_viec, mo_ta='goi API'):
        self.goi.append(mo_ta)
        if mo_ta.startswith('Refine'):
            return self.refines.pop(0)
        if mo_ta.startswith('Boc bang'):
            return self.raw
        raise AssertionError(mo_ta)

    def tong_ket(self):
        pass


def refine_mau(tieu_de, chu_de):
    return f'# {tieu_de}\n\n## 1. Tóm tắt 3 câu\nCâu một. Câu hai. Câu ba.\n\n***\n\n# EN\n\nCHU_DE: {chu_de}'


class PipelineTests(unittest.TestCase):
    """Gia lap Menu 2/3/4 voi Gemini mock tren mot repo tam."""
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for d in ('data/input', 'data/output', 'data/html', 'bin'):
            (self.root / d).mkdir(parents=True)
        self.table = self.root / 'data/input/build-audio2md.md'
        self.table.write_text(
            '| STT | Link | Tên file - tiêu đề | Thời gian | Raw | Refine | Status |\n'
            '| --- | --- | --- | --- | --- | --- | --- |\n'
            '| 2 | vo cuc.mp4 | vo cuc | 01/01/26 | [[vo cuc_raw]] | [[vo cuc_refine]] | Done |\n'
            '| 1 | https://www.youtube.com/watch?v=old1 | Bài cũ | 01/01/26 | [[001_Bai cu_raw]] | [[001_Bai cu_refine]] | Done |\n',
            encoding='utf-8')
        out = self.root / 'data/output'
        for n in ('001_Bai cu_raw', 'vo cuc_raw'):
            (out / f'{n}.md').write_text('> **Reference:** x\n\nraw', encoding='utf-8')
        for n in ('001_Bai cu_refine', 'vo cuc_refine'):
            (out / f'{n}.md').write_text('# T\n\nrefine', encoding='utf-8')
        self.topics = self.root / 'data/html/topics.json'
        self.topics.write_text(json.dumps({'topics': [{'id': 'ai', 'ten': 'AI & công cụ', 'order': 1}], 'gan': {'001': 'ai'}}, ensure_ascii=False), encoding='utf-8')
        self.list_file = self.root / 'list.txt'

    def tearDown(self):
        self.tmp.cleanup()

    def chay_main(self, items, pool, exe=None):
        self.list_file.write_text('\n'.join(items) + '\n', encoding='utf-8')
        patches = [
            patch.object(app, 'BASE_DIR', str(self.root)),
            patch.object(app, 'INPUT_DIR', str(self.root / 'data/input')),
            patch.object(app, 'OUTPUT_DIR', str(self.root / 'data/output')),
            patch.object(app, 'TOPICS_FILE', str(self.topics)),
            patch.object(app, 'HTML_EXE', str(exe or (self.root / 'bin/khong-co.exe'))),
            patch.object(app, 'FORCE_OVERWRITE', False),
            patch.object(app, 'SAVE_MP3', False),
            patch.object(app, 'GeminiPool', return_value=pool),
            patch.object(app, 'thu_tung_client', side_effect=lambda *a, **k: ({'title': self.tieu_de.pop(0)}, 'default')),
            patch.object(app, 'download_media', return_value=('Lời nói gốc của video.', None, 'x')),
            patch.object(sys, 'argv', ['main_audio2md.py', str(self.list_file)]),
        ]
        for p in patches:
            p.start()
        try:
            with redirect_stdout(io.StringIO()) as out:
                app.main()
        finally:
            for p in reversed(patches):
                p.stop()
        return out.getvalue()

    def test_file_cuc_bo_vao_bang_voi_stt_nnn(self):
        clip = self.root / 'data/input' / 'My Clip.mp4'
        clip.write_bytes(b'0')
        self.tieu_de = []
        pool = FakePool([refine_mau('Clip', 'ai')])
        log = self.chay_main([str(clip)], pool)
        self.assertIn('[WARN]', log)  # thieu exe -> chi canh bao
        bang = self.table.read_text(encoding='utf-8')
        self.assertRegex(bang, r'\| 3 \| My Clip\.mp4 \| My Clip \|')
        self.assertIn('[[003_My Clip_raw]]', bang)
        self.assertIn('[[003_My Clip_refine]]', bang)
        self.assertTrue((self.root / 'data/output/003_My Clip_raw.md').exists())
        refine = (self.root / 'data/output/003_My Clip_refine.md').read_text(encoding='utf-8')
        self.assertNotIn('CHU_DE', refine)
        self.assertEqual(json.loads(self.topics.read_text(encoding='utf-8'))['gan']['003'], 'ai')
        # dong file cuc bo da co: STT cu, ten file cu (khong NNN)
        stt_max, theo = app.doc_stt_hien_co(str(self.table))
        self.assertEqual(stt_max, 3)
        self.assertEqual(theo[app.khoa_item('D:\\x\\VO CUC.mp4')], 2)
        self.assertEqual(app.ten_file_trong_bang(str(self.table), app.khoa_item('vo cuc.mp4')), 'vo cuc')

    @unittest.skipUnless(REAL_EXE.exists(), 'chua build bin/audio2md-html.exe')
    def test_menu4_bai_moi_vao_dung_tab_html(self):
        shutil.copytree(REPO / 'resources/journal-html/assets', self.root / 'resources/journal-html/assets')
        self.tieu_de = ['Bài AI mới', 'Bài sức khỏe']
        pool = FakePool([refine_mau('AI', 'ai'), refine_mau('SK', 'MOI: Sức khỏe')])
        log = self.chay_main(['https://www.youtube.com/watch?v=new2', 'https://www.youtube.com/watch?v=new3'], pool, exe=REAL_EXE)
        self.assertEqual(pool.goi, ["Refine '003_Bai AI moi'", "Refine '004_Bai suc khoe'"])
        html_path = self.root / 'audio2md.html'
        self.assertTrue(html_path.exists(), log)
        html = html_path.read_text(encoding='utf-8')
        # vo cuc giu STT 2 -> link moi lay STT 3, 4
        self.assertEqual(json.loads(self.topics.read_text(encoding='utf-8'))['gan'], {'001': 'ai', '003': 'ai', '004': 'suc-khoe'})

        def tab(g):
            m = re.search(r'<div class="tabs-s" data-g="%s" role="tablist">(.*?)</div>' % re.escape(g), html)
            self.assertIsNotNone(m, g)
            return re.findall(r'data-t="(b\d+)"', m.group(1))
        self.assertEqual(tab('g-ai'), ['b003', 'b001'])
        self.assertEqual(tab('g-suc-khoe'), ['b004'])
        self.assertEqual(tab('g-chua-phan-loai'), ['b002'])
        self.assertIn('>Sức khỏe <span class="small">(1)</span></a>', html)
        self.assertNotIn('fonts.googleapis.com', html)
        self.assertIn('[HTML] ok audio2md.html', log)


class PhanLoaiChuDeTests(unittest.TestCase):
    def test_tom_tat_va_chia_lo(self):
        self.assertEqual(plcd.tom_tat_tu_md('# T\n\n## 1. Tóm tắt 3 câu\nA b.\nC.\n\n## 2. Bài học\n- x'), 'A b. C.')
        self.assertEqual(plcd.tom_tat_tu_md('# 1. Tiêu đề\nX\n## 2. Tóm tắt 3 câu\nCũ.\n## 3. Y'), 'Cũ.')
        self.assertEqual([len(l) for l in plcd.chia_lo(list(range(45)), 20)], [20, 20, 5])

    def test_gop_ket_qua_kiem_gan(self):
        draft = {'topics': [{'id': 'ai', 'ten': 'AI', 'order': 1}], 'gan': {}}
        lo = [{'stt': 1}, {'stt': 2}, {'stt': 3}]
        kq = plcd.doc_json_tra_ve('```json\n{"topics":[{"id":"suc-khoe","ten":"Sức khỏe"}],"gan":{"001":"ai","2":"suc-khoe","099":"ai","003":"la"}}\n```')
        w = plcd.gop_ket_qua(draft, kq, lo)
        self.assertEqual(draft['gan'], {'001': 'ai', '002': 'suc-khoe'})
        self.assertEqual(draft['topics'][1]['order'], 2)
        self.assertTrue(any('099' in x for x in w) and any("'la'" in x for x in w))
        self.assertEqual(plcd.thong_ke(draft), {'ai': 1, 'suc-khoe': 1})

    def test_dry_run_khong_goi_api(self):
        with patch('gemini_pool.GeminiPool', side_effect=AssertionError('khong duoc goi')), redirect_stdout(io.StringIO()) as out:
            self.assertEqual(plcd.main(['--dry-run']), 0)
        self.assertIn('[DRY-RUN] Khong goi API', out.getvalue())


if __name__ == '__main__':
    unittest.main()
