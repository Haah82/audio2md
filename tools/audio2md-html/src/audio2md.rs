//! Dung audio2md.html: tab = chu de (data/html/topics.json), subtab = bai viet (dong bang data/input/build-audio2md.md).
//!
//! Noi dung subtab: dong meta (STT, link goc, thoi gian, chu de), ban Refine (md -> HTML bang `md`), roi
//! <details> Ban Raw (nguyen tac). Raw dat trong <template> va chi gan vao DOM khi mo <details> de trang nhe
//! (~115 bai). Bai chua gan chu de -> tab "Chua phan loai". Bai thieu Refine -> hien Raw, nhan "Chua co Refine".
//! Ghi file atomic (file tam + rename). --strict: co canh bao (link gay, STT trong topics.json khong co trong bang,
//! chu de la) thi khong ghi.
use super::{esc, inject_kit, md, opt, read_text, split_row, today, Ctx};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

pub const BANG: &str = "data/input/build-audio2md.md";
pub const TOPICS: &str = "data/html/topics.json";
pub const OUTPUT_DIR: &str = "data/output";
pub const OUT_MAC_DINH: &str = "audio2md.html";
const SLUG: &str = "audio2md";
const ID_CHUA: &str = "chua-phan-loai";
const TEN_CHUA: &str = "Chưa phân loại";

/// Mot dong bang build-audio2md.md.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub stt: u32,
    pub link: String,
    pub title: String,
    pub time: String,
    /// ten wikilink (khong .md); None neu o Raw khong co [[...]]
    pub raw: Option<String>,
    pub refine: Option<String>,
    /// chu thich trong o Raw khi khong co link (vd "Raw da bi xoa ...")
    pub raw_note: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct Topic {
    pub id: String,
    pub ten: String,
    pub order: i64,
}

/// Escape cho gia tri thuoc tinh (them dau nhay kep).
fn esc_attr(s: &str) -> String {
    esc(s).replace('"', "&quot;")
}

fn wikilink(cell: &str) -> Option<String> {
    static W: OnceLock<Regex> = OnceLock::new();
    // moi o chi mot wikilink; tham lam toi "]]" cuoi de giu ten co dau ngoac vuong (vd "[ɫ]" o STT 102)
    let w = W.get_or_init(|| Regex::new(r"\[\[(.*)\]\]").unwrap());
    let c = w.captures(cell)?;
    let name = c[1].split('|').next().unwrap_or("").trim().trim_end_matches(".md").to_string();
    if name.is_empty() { None } else { Some(name) }
}

/// Doc bang: moi dong bat dau '|' co o dau la so (STT) va du 6 cot.
pub fn parse_table(text: &str) -> Vec<Row> {
    text.lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .map(split_row)
        .filter(|c| c.len() >= 6)
        .filter_map(|c| {
            let stt = c[0].trim().parse::<u32>().ok()?;
            let raw = wikilink(&c[4]);
            Some(Row {
                stt,
                link: c[1].trim().to_string(),
                title: c[2].trim().to_string(),
                time: c[3].trim().to_string(),
                raw_note: if raw.is_none() { c[4].trim().to_string() } else { String::new() },
                raw,
                refine: wikilink(&c[5]),
                status: c.get(6).map(|s| s.trim().to_string()).unwrap_or_default(),
            })
        })
        .collect()
}

/// topics.json -> (chu de theo order, gan STT -> id). Khoa gan la "NNN" hoac so; khoa la -> canh bao.
pub fn parse_topics(v: &Value, warn: &mut Vec<String>) -> (Vec<Topic>, BTreeMap<u32, String>) {
    let mut topics: Vec<Topic> = v
        .get("topics")
        .and_then(|t| t.as_array())
        .map(|a| {
            a.iter()
                .map(|t| Topic {
                    id: t.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    ten: t.get("ten").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    order: t.get("order").and_then(|x| x.as_i64()).unwrap_or(i64::MAX),
                })
                .collect()
        })
        .unwrap_or_default();
    let mut seen = HashSet::new();
    topics.retain(|t| {
        if t.id.is_empty() {
            warn.push("topics.json: chu de thieu 'id'".into());
            return false;
        }
        if !seen.insert(t.id.clone()) {
            warn.push(format!("topics.json: chu de '{}' trung id", t.id));
            return false;
        }
        true
    });
    topics.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
    let mut gan = BTreeMap::new();
    if let Some(o) = v.get("gan").and_then(|g| g.as_object()) {
        for (k, id) in o {
            match (k.trim().parse::<u32>(), id.as_str()) {
                (Ok(n), Some(id)) => {
                    gan.insert(n, id.to_string());
                }
                _ => warn.push(format!("topics.json: gan '{k}' khong hop le (can \"NNN\": \"id chu de\")")),
            }
        }
    }
    (topics, gan)
}

/// Cat chuoi theo ky tu (khong cat giua UTF-8), them "…".
fn short(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= n {
        s.to_string()
    } else {
        format!("{}…", c[..n].iter().collect::<String>().trim_end())
    }
}

/// Bo phan thong ke mang xa hoi ("65K views · 1.4K reactions - ") va duoi "#hashtag"/"| kenh" khoi tieu de.
pub fn tieu_de_sach(t: &str) -> String {
    let mut s = t.trim();
    let low = s.to_lowercase();
    if s.chars().next().map_or(false, |c| c.is_ascii_digit()) {
        if let Some(i) = low.find("reactions") {
            if i < 60 && low[..i].contains("views") {
                s = s[i + "reactions".len()..].trim_start_matches(|c: char| c == ' ' || c == '-' || c == '·').trim();
            }
        }
    }
    let cut = s.find(|c| c == '#' || c == '|').unwrap_or(s.len());
    let r = s[..cut].trim();
    if r.is_empty() { t.trim().to_string() } else { r.to_string() }
}

/// Ten subtab: ten_ngan trong topics.json (5-15 ky tu) neu co, khong thi tieu de da lam sach, cat 15 ky tu.
fn ten_subtab(r: &Row, ten_ngan: &BTreeMap<u32, String>) -> String {
    match ten_ngan.get(&r.stt) {
        Some(t) if !t.trim().is_empty() => short(t.trim(), 15),
        _ => short(&tieu_de_sach(&r.title), 15),
    }
}

fn parse_ten_ngan(v: &Value) -> BTreeMap<u32, String> {
    let mut m = BTreeMap::new();
    if let Some(o) = v.get("ten_ngan").and_then(|g| g.as_object()) {
        for (k, t) in o {
            if let (Ok(n), Some(t)) = (k.trim().parse::<u32>(), t.as_str()) {
                m.insert(n, t.to_string());
            }
        }
    }
    m
}

/// id tab an toan cho thuoc tinh/selector: chi [a-z0-9-].
fn safe_id(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if t.is_empty() { "x".into() } else { t }
}

/// Raw: giu nguyen van, chi escape; doan cach bang dong trong, xuong dong -> <br>.
pub fn raw_html(text: &str) -> String {
    let t = text.replace("\r\n", "\n");
    t.split("\n\n")
        .map(|p| p.trim_matches('\n'))
        .filter(|p| !p.trim().is_empty())
        .map(|p| format!("<p>{}</p>", p.split('\n').map(esc).collect::<Vec<_>>().join("<br>")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Refine: dong dau "# Tieu de" thanh lede, phan con lai qua md() (khong directive).
fn refine_html(text: &str, root: &Path) -> String {
    let t = text.replace("\r\n", "\n");
    let t = t.trim_start_matches('\u{feff}');
    let (lede, body) = match t.split_once('\n') {
        Some((f, b)) if f.starts_with("# ") => (Some(f[2..].trim().to_string()), b.to_string()),
        _ if t.starts_with("# ") && !t.contains('\n') => (Some(t[2..].trim().to_string()), String::new()),
        _ => (None, t.to_string()),
    };
    let nul = Value::Null;
    let mut ctx = Ctx { root, journal: &nul, warn: Vec::new(), directives: false };
    let h = md(&body, &mut ctx);
    match lede {
        Some(l) => format!("<p class=\"lede\">{}</p>\n{}", esc(&l), h),
        None => h,
    }
}

pub struct Page {
    pub html: String,
    pub warn: Vec<String>,
    pub tabs: usize,
    pub subtabs: usize,
    pub rows: usize,
    pub chua: usize,
    /// (id tab, ten tab, cac STT) theo thu tu hien (test, kiem tra)
    #[allow(dead_code)]
    pub groups: Vec<(String, String, Vec<u32>)>,
}

const CSS: &str = "<style>/* audio2md-html */\n.meta{display:flex;flex-wrap:wrap;gap:4px 14px;margin:0 0 14px;color:var(--mut)}\n.meta a{word-break:break-all}\n.refine .lede{font-weight:600;font-size:18px}\n.refine hr{border:0;border-top:1px solid var(--line);margin:24px 0}\n.plain li.sub{margin-left:22px;list-style:circle}\ndetails.raw{margin:24px 0 0;border:1px solid var(--line);border-radius:10px;background:var(--surface);padding:8px 16px}\ndetails.raw>summary{cursor:pointer;font-weight:600;color:var(--accent);padding:4px 0}\ndetails.raw p{max-width:92ch}\n</style>\n";

/// Gan Raw khi mo <details> (toggle khong noi bot -> bat o pha capture).
const HYDRATE: &str = "<script>document.addEventListener('toggle',function(e){var d=e.target;if(!d||d.tagName!=='DETAILS'||!d.open)return;var t=d.querySelector(':scope>template');if(t){d.appendChild(t.content.cloneNode(true));t.remove()}},true);</script>\n";

/// Lap trang tu mau + du lieu (ham thuan de test). `file(name)` tra noi dung data/output/<name>.md neu co.
pub fn render(tpl: &str, kit: &str, rows: &[Row], topics_v: &Value, file: &dyn Fn(&str) -> Option<String>, root: &Path, ngay: &str) -> Result<Page, String> {
    let mut warn = Vec::new();
    let (topics, gan) = parse_topics(topics_v, &mut warn);
    let ten_ngan = parse_ten_ngan(topics_v);
    let ids: HashSet<&str> = topics.iter().map(|t| t.id.as_str()).collect();
    // kiem bang
    let mut seen = HashSet::new();
    for r in rows {
        if !seen.insert(r.stt) {
            warn.push(format!("bang: STT {} trung", r.stt));
        }
        if r.raw.is_none() && r.refine.is_none() {
            warn.push(format!("bang: STT {} khong co ca Raw lan Refine", r.stt));
        }
    }
    for (n, id) in &gan {
        if !seen.contains(n) {
            warn.push(format!("topics.json: STT {n:03} (gan '{id}') khong co trong bang"));
        } else if !ids.contains(id.as_str()) {
            warn.push(format!("topics.json: STT {n:03} gan chu de '{id}' khong co trong topics"));
        }
    }
    // doc noi dung + kiem link gay
    let mut content: HashMap<u32, (Option<String>, Option<String>)> = HashMap::new();
    for r in rows {
        let mut get = |name: &Option<String>| -> Option<String> {
            let n = name.as_ref()?;
            let t = file(n);
            if t.is_none() {
                warn.push(format!("link gay: [[{n}]] (STT {:03}) khong co {OUTPUT_DIR}/{n}.md", r.stt));
            }
            t
        };
        let raw = get(&r.raw);
        let refine = get(&r.refine);
        content.insert(r.stt, (raw, refine));
    }
    // nhom
    let mut sorted: Vec<&Row> = rows.iter().collect();
    sorted.sort_by(|a, b| b.stt.cmp(&a.stt));
    let mut groups: Vec<(String, String, Vec<&Row>)> = Vec::new();
    for t in &topics {
        let rs: Vec<&Row> = sorted.iter().copied().filter(|r| gan.get(&r.stt).map(|g| g == &t.id).unwrap_or(false)).collect();
        if !rs.is_empty() {
            groups.push((format!("g-{}", safe_id(&t.id)), if t.ten.is_empty() { t.id.clone() } else { t.ten.clone() }, rs));
        }
    }
    let chua: Vec<&Row> = sorted.iter().copied().filter(|r| gan.get(&r.stt).map(|g| !ids.contains(g.as_str())).unwrap_or(true)).collect();
    let n_chua = chua.len();
    if !chua.is_empty() {
        groups.push((format!("g-{ID_CHUA}"), TEN_CHUA.to_string(), chua));
    }
    let topic_name: HashMap<&str, &str> = topics.iter().map(|t| (t.id.as_str(), t.ten.as_str())).collect();

    // head: bo font CDN (offline), them CSS rieng
    let body_at = tpl.find("<body>").ok_or("template.html: khong thay <body>")?;
    let mut head: String = tpl[..body_at]
        .lines()
        .filter(|l| !l.contains("fonts.googleapis.com") && !l.contains("fonts.gstatic.com"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("__TITLE__", "audio2md - thư viện bài")
        .replace("__SLUG__", SLUG);
    if let Some(k) = head.find("</head>") {
        head.insert_str(k, CSS);
    }
    head.push_str("\n<body>\n");
    let ti = tpl.find("<script>(function(){\nvar KEY=").ok_or("template.html: khong thay khoi script tab")?;
    let tail = tpl[ti..].replace("__SLUG__", SLUG);

    let n_refine_thieu = rows.iter().filter(|r| content.get(&r.stt).map(|c| c.1.is_none()).unwrap_or(true)).count();
    let n_topic_tabs = groups.len() - if n_chua > 0 { 1 } else { 0 };
    let stat = |cls: &str, b: String, s: &str| format!(r#"<div class="{cls}"><b>{}</b><span>{}</span></div>"#, esc(&b), esc(s));
    let mut b: Vec<String> = Vec::new();
    b.push(format!(
        r#"<div class="hero"><div class="in"><header class="top"><p class="eyebrow">audio2md &middot; thư viện bài</p><h1>audio2md</h1><p class="lede">Bản Refine (song ngữ) của từng video, audio; bản Raw nguyên tác thu gọn bên dưới mỗi bài. Tab là chủ đề, tab con là bài (mới nhất trước).</p><p class="small hero-note">Dựng bằng <code>audio2md-html</code> từ <code>{BANG}</code>, <code>{OUTPUT_DIR}/</code> và <code>{TOPICS}</code>. Cập nhật: <time>{}</time>.</p></header><section class="stats">{}{}{}{}</section></div></div>"#,
        esc(ngay),
        stat("stat", rows.len().to_string(), "bài"),
        stat("stat", n_topic_tabs.to_string(), "chủ đề"),
        stat(if n_chua > 0 { "stat warn" } else { "stat ok" }, n_chua.to_string(), "chưa phân loại"),
        stat(if n_refine_thieu > 0 { "stat warn" } else { "stat ok" }, n_refine_thieu.to_string(), "chưa có Refine"),
    ));
    let pid = |r: &Row| format!("b{:03}", r.stt);
    let mut nav = String::from(r#"<nav class="tabsbar" aria-label="Tab"><div class="in"><div class="tabs-g" role="tablist">"#);
    for (g, lab, rs) in &groups {
        nav.push_str(&format!(r##"<a href="#{}" role="tab" data-g="{}">{} <span class="small">({})</span></a>"##, pid(rs[0]), g, esc(lab), rs.len()));
    }
    nav.push_str(r#"</div></div><div class="subbar"><div class="in">"#);
    for (g, _, rs) in &groups {
        nav.push_str(&format!(r#"<div class="tabs-s" data-g="{g}" role="tablist">"#));
        for r in rs {
            let id = pid(r);
            nav.push_str(&format!(r##"<a href="#{id}" role="tab" data-t="{id}" title="{}">{:03} · {}</a>"##, esc_attr(&tieu_de_sach(&r.title)), r.stt, esc(&ten_subtab(r, &ten_ngan))));
        }
        nav.push_str("</div>");
    }
    nav.push_str("</div></div></nav>");
    b.push(nav);
    b.push(r#"<main class="wrap">"#.into());
    for (_, lab, rs) in &groups {
        for r in rs {
            let (raw, refine) = content.get(&r.stt).cloned().unwrap_or((None, None));
            let mut pills = String::new();
            if refine.is_none() {
                pills.push_str(r#" <span class="pill warn">Chưa có Refine</span>"#);
            }
            if raw.is_none() {
                pills.push_str(r#" <span class="pill info">Chưa có Raw</span>"#);
            }
            let link = if r.link.starts_with("http://") || r.link.starts_with("https://") {
                format!(r#"<a href="{}" rel="noopener" target="_blank">{}</a>"#, esc_attr(&r.link), esc(&short(&r.link, 60)))
            } else {
                format!("<span>Tệp cục bộ: <code>{}</code></span>", esc(&r.link))
            };
            let topic = gan.get(&r.stt).and_then(|g| topic_name.get(g.as_str()).copied()).unwrap_or(lab.as_str());
            let mut s = format!(
                "<section class=\"pane\" id=\"{}\"><h2>{}{pills}</h2>\n<p class=\"meta small\"><span>STT <b>{:03}</b></span>{link}<span><time>{}</time></span><span>Chủ đề: {}</span></p>\n",
                pid(r),
                esc(&tieu_de_sach(&r.title)),
                r.stt,
                esc(&r.time),
                esc(topic)
            );
            match &refine {
                Some(t) => s.push_str(&format!("<div class=\"refine\">{}</div>\n", refine_html(t, root))),
                None => s.push_str("<div class=\"callout\">Bài này chưa có bản Refine; bản Raw hiện ngay bên dưới.</div>\n"),
            }
            match (&raw, &refine) {
                (Some(t), Some(_)) => s.push_str(&format!(
                    "<details class=\"raw\"><summary>Bản Raw (nguyên tác)</summary><template><div class=\"rawtxt\">{}</div></template></details>\n",
                    raw_html(t)
                )),
                (Some(t), None) => s.push_str(&format!("<details class=\"raw\" open><summary>Bản Raw (nguyên tác)</summary><div class=\"rawtxt\">{}</div></details>\n", raw_html(t))),
                (None, _) => {
                    let note = if r.raw_note.is_empty() { "Không có bản Raw.".to_string() } else { r.raw_note.clone() };
                    s.push_str(&format!("<p class=\"mut small\">Bản Raw: {}</p>\n", esc(&note)));
                }
            }
            s.push_str("</section>");
            b.push(s);
        }
    }
    b.push("</main>".into());
    b.push(HYDRATE.trim_end().into());
    let page = format!("{}{}\n{}", head, b.join("\n"), tail);
    let page = inject_kit(&page, kit);
    let subtabs = groups.iter().map(|g| g.2.len()).sum();
    Ok(Page {
        html: page,
        warn,
        tabs: groups.len(),
        subtabs,
        rows: rows.len(),
        chua: n_chua,
        groups: groups.iter().map(|(g, l, rs)| (g.clone(), l.clone(), rs.iter().map(|r| r.stt).collect())).collect(),
    })
}

/// Ghi atomic: file tam canh file dich roi rename (Windows: MoveFileEx REPLACE_EXISTING).
pub fn write_atomic(out: &Path, data: &str) -> Result<(), String> {
    let tmp = out.with_extension("html.tmp");
    fs::write(&tmp, data).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, out).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", out.display())
    })
}

pub fn build_page(root: &Path) -> Result<Page, String> {
    let rows = parse_table(&read_text(&root.join(BANG))?);
    if rows.is_empty() {
        return Err(format!("{BANG}: khong doc duoc dong nao"));
    }
    let tp = root.join(TOPICS);
    let topics: Value = if tp.exists() {
        serde_json::from_str(&read_text(&tp)?).map_err(|e| format!("{TOPICS}: JSON loi {e}"))?
    } else {
        serde_json::json!({"topics": [], "gan": {}})
    };
    let (tpl, kit) = super::assets(root)?;
    let dir = root.join(OUTPUT_DIR);
    let file = |n: &str| -> Option<String> {
        let p = dir.join(format!("{n}.md"));
        if p.is_file() { read_text(&p).ok() } else { None }
    };
    render(&tpl, &kit, &rows, &topics, &file, root, &today())
}

pub fn cmd(root: &Path, args: &[String]) -> Result<bool, String> {
    let p = build_page(root)?;
    for w in &p.warn {
        eprintln!("canh bao: {w}");
    }
    let out = root.join(opt(args, "--out").unwrap_or_else(|| OUT_MAC_DINH.into()));
    let summary = format!(
        "{} {} bytes; tab {}; subtab {}; bai {}; chua phan loai {}; canh bao {}",
        out.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
        p.html.len(),
        p.tabs,
        p.subtabs,
        p.rows,
        p.chua,
        p.warn.len()
    );
    if args[0] == "check" {
        println!("check {summary}");
        return Ok(p.warn.is_empty());
    }
    if args.iter().any(|a| a == "--strict") && !p.warn.is_empty() {
        return Err(format!("--strict: {} canh bao, khong ghi file", p.warn.len()));
    }
    write_atomic(&out, &p.html)?;
    println!("ok {summary}");
    Ok(p.warn.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tieu_de_bo_thong_ke_mang_xa_hoi() {
        assert_eq!(tieu_de_sach("65K views · 1.4K reactions - THE WING CHUN #a"), "THE WING CHUN");
        assert_eq!(tieu_de_sach("Deep Work | Kenh"), "Deep Work");
        assert_eq!(tieu_de_sach("Bài thường"), "Bài thường");
    }

    const TPL: &str = "<!DOCTYPE html><html><head><title>__TITLE__</title>\n<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?x\">\n</head>\n<body>\n<p>mau</p>\n<script>(function(){\nvar KEY='impl-__SLUG__';\n})();</script>\n</body></html>";
    const KIT: &str = "<!-- MOBILE-KIT:BEGIN test -->\n<script>/*kit*/</script>\n<!-- MOBILE-KIT:END -->";
    const BANG_MAU: &str = "\n| STT | Link | Tên | Thời gian | Raw | Refine | Status |\n| --- | --- | --- | --- | --- | --- | --- |\n| 12 | https://x.y/a | Bài A | 01/01/26 | [[012_A_raw]] | [[012_A_refine]] | Done |\n| 9 | https://x.y/b | Bài B | 02/01/26 | [[009_B_raw]] | | Raw only |\n| 7 | https://x.y/c | Bài C | 03/01/26 | (Raw đã bị xóa) | [[007_C_refine]] | Refine only |\n| 3 | vo cuc.mp4 | Bài D | 04/01/26 | [[vo cuc_raw]] | [[vo cuc_refine]] | Done |\n";

    fn files(n: &str) -> Option<String> {
        match n {
            "012_A_raw" => Some("> **Reference:** https://x.y/a\n\nlời nói A".into()),
            "012_A_refine" => Some("# Tiêu đề A\n\n## 1. Tóm tắt 3 câu\nAAA\n\n## 2. Bài học\n- một\n  - con\n* hai\n".into()),
            "009_B_raw" => Some("lời B dòng 1\nlời B dòng 2".into()),
            "007_C_refine" => Some("# C\n\nnội dung C".into()),
            "vo cuc_raw" => Some("vô cực".into()),
            "vo cuc_refine" => Some("# D\n\nâm dương".into()),
            _ => None,
        }
    }

    fn page(topics: Value) -> Page {
        render(TPL, KIT, &parse_table(BANG_MAU), &topics, &files, Path::new("."), "13/12/2026").unwrap()
    }

    #[test]
    fn bang_doc_dung_cot_va_wikilink() {
        let rows = parse_table(BANG_MAU);
        assert_eq!(rows.len(), 4, "bo dong tieu de va dong ---");
        assert_eq!(rows[0].stt, 12);
        assert_eq!(rows[0].raw.as_deref(), Some("012_A_raw"));
        assert_eq!(rows[0].refine.as_deref(), Some("012_A_refine"));
        assert_eq!(rows[1].refine, None);
        assert_eq!(rows[1].status, "Raw only");
        assert_eq!(rows[2].raw, None);
        assert_eq!(rows[2].raw_note, "(Raw đã bị xóa)");
        assert_eq!(rows[3].link, "vo cuc.mp4");
        assert_eq!(wikilink("[[a b|nhan]]").as_deref(), Some("a b"));
        assert_eq!(wikilink("[[102_The Light L _l_ and Dark L [ɫ] in_raw]]").as_deref(), Some("102_The Light L _l_ and Dark L [ɫ] in_raw"));
    }

    #[test]
    fn tab_theo_order_subtab_stt_giam_dan() {
        let p = page(json!({"topics": [{"id": "z", "ten": "Zeta", "order": 2}, {"id": "a", "ten": "Alpha", "order": 1}],
                             "gan": {"003": "z", "012": "z", "009": "a", "7": "a"}}));
        assert!(p.warn.is_empty(), "{:?}", p.warn);
        assert_eq!(p.groups.iter().map(|g| g.1.as_str()).collect::<Vec<_>>(), vec!["Alpha", "Zeta"]);
        assert_eq!(p.groups[0].2, vec![9, 7]);
        assert_eq!(p.groups[1].2, vec![12, 3]);
        assert_eq!(p.chua, 0);
        assert_eq!(p.subtabs, 4);
        assert!(p.html.contains(r##"data-t="b012""##));
        assert!(p.html.contains("012 · Bài A"));
    }

    #[test]
    fn bai_chua_gan_vao_tab_chua_phan_loai() {
        let p = page(json!({"topics": [{"id": "a", "ten": "Alpha", "order": 1}], "gan": {"012": "a"}}));
        assert_eq!(p.tabs, 2);
        let last = p.groups.last().unwrap();
        assert_eq!(last.1, "Chưa phân loại");
        assert_eq!(last.2, vec![9, 7, 3]);
        assert_eq!(p.chua, 3);
        // topics rong: moi bai vao Chua phan loai, khong canh bao
        let p = page(json!({"topics": [], "gan": {}}));
        assert!(p.warn.is_empty());
        assert_eq!(p.tabs, 1);
        assert_eq!(p.chua, 4);
    }

    #[test]
    fn bai_thieu_refine_hien_raw_va_nhan() {
        let p = page(json!({"topics": [], "gan": {}}));
        let s = p.html.find(r#"id="b009""#).unwrap();
        let pane = &p.html[s..s + p.html[s..].find("</section>").unwrap()];
        assert!(pane.contains("Chưa có Refine"));
        assert!(pane.contains("<details class=\"raw\" open>"));
        assert!(pane.contains("lời B dòng 1<br>lời B dòng 2"));
        assert!(!pane.contains("<template>"), "bai thieu Refine: Raw hien ngay");
        // bai du: Raw trong template, thu gon
        let s = p.html.find(r#"id="b012""#).unwrap();
        let pane = &p.html[s..s + p.html[s..].find("</section>").unwrap()];
        assert!(pane.contains("<details class=\"raw\"><summary>Bản Raw (nguyên tác)</summary><template>"));
        assert!(pane.contains(r#"<p class="lede">Tiêu đề A</p>"#));
        assert!(pane.contains(r#"<li class="sub">con</li>"#));
        assert!(pane.contains("<li>hai</li>"));
        // bai thieu Raw: chu thich trong bang
        assert!(p.html.contains("Bản Raw: (Raw đã bị xóa)"));
        // file cuc bo: khong thanh link
        assert!(p.html.contains("Tệp cục bộ: <code>vo cuc.mp4</code>"));
    }

    #[test]
    fn script_trong_noi_dung_bi_escape() {
        let bang = "| 1 | https://a.b/\"onmouseover=\"x | <script>alert(1)</script> | t | [[r]] | [[f]] | Done |";
        let f = |n: &str| -> Option<String> {
            match n {
                "r" => Some("<script>alert('raw')</script>".into()),
                "f" => Some("# <script>t</script>\n\n<img src=x onerror=alert(1)>\n\n[x](https://a.b/\"onclick=\"y)\n\n@@include .env".into()),
                _ => None,
            }
        };
        let p = render(TPL, KIT, &parse_table(bang), &json!({}), &f, Path::new("."), "13/12/2026").unwrap();
        let body = &p.html[p.html.find("<main").unwrap()..p.html.find("</main>").unwrap()];
        assert!(!body.contains("<script>"), "{body}");
        assert!(!body.contains("<img"));
        assert!(body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(body.contains("&lt;script&gt;alert('raw')&lt;/script&gt;"));
        assert!(!body.contains("<a href=\"https://a.b/\"onclick"), "link inline khong duoc chen thuoc tinh");
        assert!(body.contains("href=\"https://a.b/&quot;onmouseover=&quot;x\""));
        assert!(body.contains("@@include .env"), "khong chay directive trong md bai");
        // khong con font CDN; kit da gan
        assert!(!p.html.contains("fonts.googleapis.com"));
        assert!(p.html.contains("/*kit*/"));
        assert!(p.html.contains("impl-audio2md"));
    }

    #[test]
    fn strict_canh_bao_link_gay_va_stt_la() {
        let bang = "| 5 | https://a | A | t | [[khong_co_raw]] | [[f]] | Done |";
        let f = |n: &str| if n == "f" { Some("# F\n\nx".to_string()) } else { None };
        let p = render(TPL, KIT, &parse_table(bang), &json!({"topics": [{"id": "a", "ten": "A", "order": 1}], "gan": {"099": "a", "005": "zz"}}), &f, Path::new("."), "x").unwrap();
        let w = p.warn.join("\n");
        assert!(w.contains("link gay: [[khong_co_raw]]"), "{w}");
        assert!(w.contains("STT 099"), "{w}");
        assert!(w.contains("'zz' khong co trong topics"), "{w}");
        assert_eq!(p.chua, 1, "gan chu de la -> Chua phan loai");
    }

    #[test]
    fn ghi_atomic_thay_file_cu() {
        let d = std::env::temp_dir().join(format!("a2m-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let out = d.join("t.html");
        fs::write(&out, "cu").unwrap();
        write_atomic(&out, "moi").unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), "moi");
        assert!(!d.join("t.html.tmp").exists());
        let _ = fs::remove_dir_all(&d);
    }
}
