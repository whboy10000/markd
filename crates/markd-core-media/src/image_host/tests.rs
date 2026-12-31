use super::*;

fn cfg() -> ImageHostConfig {
    ImageHostConfig {
        kind: ImageHostKind::Gitee,
        owner: "domitius".into(),
        repo: "markd_images".into(),
        branch: "master".into(),
        dir: "images".into(),
        path_pattern: "{year}/{month}/{day}".into(),
        token: "token".into(),
        public_base: String::new(),
        github_jsdelivr: false,
        oss_region: "oss-cn-shanghai".into(),
        oss_bucket: "my-bucket".into(),
        oss_access_key_id: "LTAItestid".into(),
        oss_access_key_secret: "testsecret".into(),
        qiniu_region: String::new(),
        qiniu_bucket: String::new(),
        qiniu_access_key: String::new(),
        qiniu_secret_key: String::new(),
        qiniu_domain: String::new(),
        volc_region: String::new(),
        volc_bucket: String::new(),
        volc_access_key_id: String::new(),
        volc_secret_access_key: String::new(),
        bos_region: String::new(),
        bos_bucket: String::new(),
        bos_access_key_id: String::new(),
        bos_secret_access_key: String::new(),
        obs_region: String::new(),
        obs_bucket: String::new(),
        obs_access_key_id: String::new(),
        obs_secret_access_key: String::new(),
        cos_region: String::new(),
        cos_bucket: String::new(),
        cos_secret_id: String::new(),
        cos_secret_key: String::new(),
    }
}

fn oss_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Oss;
    c
}

/// 远端文件名要去掉中文/空格，并保留合法扩展名。
#[test]
fn remote_name_is_ascii_and_keeps_ext() {
    let n = remote_name("截图 2026.png");
    assert!(n.ends_with(".png"), "{n}");
    assert!(
        n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'),
        "{n}"
    );
    assert!(n.starts_with(|c: char| c.is_ascii_digit()), "{n}");
    // 非法扩展名回退成 png。
    assert!(remote_name("a.tar.gz.bmp").ends_with(".png"));
}

#[test]
fn public_url_uses_repo_rules() {
    let c = cfg();
    assert_eq!(
        gitee_public_url(&c, "images/a.png"),
        "https://gitee.com/domitius/markd_images/raw/master/images/a.png"
    );
    let mut c = cfg();
    c.public_base = "https://cdn.example.com/img/".into();
    assert_eq!(
        gitee_public_url(&c, "images/a.png"),
        "https://cdn.example.com/img/images/a.png"
    );
}

#[test]
fn config_validation_requires_token() {
    let mut c = cfg();
    assert!(c.validate().is_ok());
    c.token.clear();
    assert!(c.validate().unwrap_err().contains("令牌"));
    c.kind = ImageHostKind::Disabled;
    assert!(c.validate().is_err());
}

#[test]
fn remote_detection() {
    assert!(is_remote("https://gitee.com/a.png"));
    assert!(is_remote("HTTP://example.com/a.png"));
    assert!(!is_remote("imgs/a.png"));
    assert!(!is_remote("/tmp/a.png"));
}

#[test]
fn name_from_url_ignores_query_and_decodes_spaces() {
    assert_eq!(
        name_from_url("https://cdn.example.com/img/my%20photo.PNG?x=1#frag"),
        "my photo.PNG"
    );
    assert_eq!(name_from_url("https://cdn.example.com/img/"), "img");
    assert_eq!(name_from_url("https://cdn.example.com/"), "image.png");
}

fn fixed_time() -> DateTimeParts {
    DateTimeParts {
        year: 2026,
        month: 11,
        day: 17,
        hour: 9,
        minute: 5,
        random: "a1b2c3".into(),
    }
}

/// 模板里没用到文件名时的空 NameParts。
fn no_name() -> NameParts<'static> {
    NameParts {
        stem: "",
        suffix: "",
    }
}

fn github_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Github;
    c.owner = "whboy10000".into();
    c.repo = "oss".into();
    c
}

/// 默认模板按年月日分文件夹。
#[test]
fn path_pattern_expands_date_parts() {
    let t = fixed_time();
    assert_eq!(
        render_path_pattern("{year}/{month}/{day}", no_name(), &t),
        "2026/11/17"
    );
    assert_eq!(
        render_path_pattern("posts/{year}-{month}/{day}", no_name(), &t),
        "posts/2026-11/17"
    );
    assert_eq!(
        render_path_pattern("{year}{month}{day}/{hour}{minute}", no_name(), &t),
        "20261117/0905"
    );
    // 留空 → 直接放在目录下
    assert_eq!(render_path_pattern("", no_name(), &t), "");
}

/// 路径清理：丢掉空段/`.`/`..`，非法字符替换成 `-`。
#[test]
fn path_pattern_is_sanitized() {
    let t = fixed_time();
    assert_eq!(
        render_path_pattern("../{year}//a b", no_name(), &t),
        "2026/a-b"
    );
    assert_eq!(render_path_pattern("/./", no_name(), &t), "");
}

/// `{random}` `{filename}` `{.suffix}` 展开成用户写的一整套模板。
#[test]
fn path_pattern_expands_random_and_file_name() {
    let t = fixed_time();
    let name = NameParts {
        stem: "screenshot",
        suffix: "png",
    };
    assert_eq!(
        render_path_pattern(
            "pics/markd/{year}_{month}_{day}_{hour}_{random}_{filename}{.suffix}",
            name,
            &t
        ),
        "pics/markd/2026_11_17_09_a1b2c3_screenshot.png"
    );
    // 不带点的 {suffix} 只给扩展名本身。
    assert_eq!(
        render_path_pattern("{filename}-{suffix}", name, &t),
        "screenshot-png"
    );
}

/// 完整对象路径 = 目录 / 模板 / 文件名。
#[test]
fn object_path_joins_dir_pattern_and_name() {
    let t = fixed_time();
    let c = cfg();
    assert_eq!(object_path(&c, "a.png", &t), "images/2026/11/17/a.png");
    let mut c = cfg();
    c.dir = "/pics/".into();
    c.path_pattern = String::new();
    assert_eq!(object_path(&c, "a.png", &t), "pics/a.png");
}

/// 模板自己写了 `{filename}` 时不再追加文件名，也不再加毫秒时间戳前缀。
#[test]
fn object_path_uses_the_name_from_the_pattern() {
    let t = fixed_time();
    let mut c = cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}_{random}_{filename}{.suffix}".into();
    assert_eq!(
        object_path(&c, "Screenshot-1.png", &t),
        "markd/2026_a1b2c3_Screenshot-1.png"
    );
    // 同一套模板下，上传用的远端文件名取清理过的原名，没有 13 位时间戳。
    assert_eq!(remote_name_for(&c, "Screenshot 1.png"), "Screenshot-1.png");
    // 默认模板（没有 {filename}）仍走「毫秒时间戳-原名」。
    let plain = cfg();
    let n = remote_name_for(&plain, "Screenshot 1.png");
    assert!(n.starts_with(|c: char| c.is_ascii_digit()), "{n}");
    assert!(n.ends_with("-Screenshot-1.png"), "{n}");
    // 模板里只有 {random}、没写 {filename}：文件名仍要追加在模板之后。
    let mut c = cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}_{random}".into();
    assert_eq!(object_path(&c, "a.png", &t), "markd/2026_a1b2c3/a.png");
}

/// 用户给的 GitHub 保存路径整条展开一遍。
#[test]
fn object_path_follows_the_github_template() {
    let t = fixed_time();
    let mut c = github_cfg();
    c.dir = String::new();
    c.path_pattern = "pics/markd/{year}_{month}_{day}_{hour}_{random}_{filename}{.suffix}".into();
    let name = remote_name_for(&c, "截图 2026.png");
    assert_eq!(name, "2026.png");
    assert_eq!(
        object_path(&c, &name, &t),
        "pics/markd/2026_11_17_09_a1b2c3_2026.png"
    );
}

/// 随机后缀：宽度钉死 6 位十六进制，高位掩掉，连发不重样。
#[test]
fn random_suffix_is_six_hex_and_distinct() {
    assert_eq!(hex_suffix(0xcd1234), "cd1234");
    assert_eq!(hex_suffix(0), "000000");
    assert_eq!(hex_suffix(1), "000001");
    assert_eq!(hex_suffix(u64::MAX), "ffffff", "超过 24 位的高位要掩掉");
    // 连发 200 次去重：只看三次会漏掉「序号与时钟同时进一格」这一类碰撞。
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200 {
        let s = random_suffix();
        assert_eq!(s.len(), 6, "{s}");
        assert!(s.bytes().all(|b| b.is_ascii_hexdigit()), "{s}");
        assert!(seen.insert(s.clone()), "连发出现重样后缀：{s}");
    }
    let t1 = now_parts().random;
    let t2 = now_parts().random;
    assert_eq!(t1.len(), 6, "{t1}");
    assert_ne!(t1, t2, "{t1} == {t2}");
}

/// 时钟进一格（2^17ns）的同时序号 +1：这两次变化不得互相抵消。
/// CI 上 `random_suffix_is_six_hex_and_distinct` 的偶发失败就是这一组。
#[test]
fn suffix_mix_does_not_cancel_the_counter_with_the_clock() {
    // 低 24 位取 0x000002 与 0x000003，正是相邻两格时钟。
    let base = 2u64 << 17;
    let a = hex_suffix(suffix_mix(base, 0));
    let b = hex_suffix(suffix_mix(base + (1 << 17), 1));
    assert_ne!(a, b, "时钟 +1 格、序号 +1 不得撞名：{a} == {b}");
    // 时钟纹丝不动时，序号本身也要能撑开 4096 个不同后缀。
    let mut seen = std::collections::HashSet::new();
    for seq in 0..4096u64 {
        assert!(
            seen.insert(hex_suffix(suffix_mix(base, seq))),
            "序号 {seq} 与前一次重样"
        );
    }
}

/// 覆盖写必须带旧 SHA，新建不能带（实测缺 SHA 时 GitHub 回 422）。
#[test]
fn github_body_only_carries_sha_when_overwriting() {
    let c = github_cfg();
    let new = github_body(&c, "pics/a.png", b"ab", None);
    assert_eq!(new["branch"].as_str(), Some("master"));
    assert!(new["message"].as_str().unwrap().contains("a.png"));
    assert!(new.get("sha").is_none(), "新建不该带 sha");
    assert_eq!(new["content"].as_str(), Some("YWI="), "内容要 base64");
    let over = github_body(&c, "pics/a.png", b"ab", Some("deadbeef"));
    assert_eq!(over["sha"].as_str(), Some("deadbeef"));
    assert_eq!(over["content"].as_str(), new["content"].as_str());
}

/// 响应里的 SHA：直接 GET 放在顶层（此时 `content` 是 base64 字符串），
/// 写入响应放在 `content` 对象下。
#[test]
fn github_sha_reads_both_shapes() {
    assert_eq!(
        github_sha_of(r#"{"content":{"sha":"aaa"},"commit":{"sha":"bbb"}}"#).as_deref(),
        Some("aaa")
    );
    assert_eq!(
        github_sha_of(r#"{"sha":"ccc"}"#).as_deref(),
        Some("ccc"),
        "顶层 SHA 也要认"
    );
    // 回归：GET 单文件的响应里 content 是 base64 字符串，把它当对象找 sha 会得到 None，
    // 于是覆盖写永远重试不上（实测 422 "sha" wasn't supplied 直接报给用户）。
    assert_eq!(
        github_sha_of(
            r#"{"path":"a.png","type":"file","encoding":"base64","content":"YWI=","sha":"ddd"}"#
        )
        .as_deref(),
        Some("ddd")
    );
    assert_eq!(github_sha_of("不是 json"), None);
    assert_eq!(
        github_sha_of(r#"{"message":"Bad credentials"}"#),
        None,
        "没有 sha 字段不能瞎猜"
    );
    assert_eq!(
        github_sha_of(r#"{"content":"YWI=","sha":null}"#),
        None,
        "sha 不是字符串时不能当成有值"
    );
}

/// 有 `download_url` 就用它，没有再按仓库规则拼。
#[test]
fn github_url_prefers_download_url() {
    let c = github_cfg();
    assert_eq!(
        github_url(
            &c,
            "pics/a.png",
            r#"{"content":{"download_url":"https://raw.example/p/a.png"}}"#
        ),
        "https://raw.example/p/a.png"
    );
    assert_eq!(
        github_url(&c, "pics/a.png", "响应不是 json"),
        "https://raw.githubusercontent.com/whboy10000/oss/master/pics/a.png"
    );
}

#[test]
fn github_endpoints_use_the_contents_api() {
    let c = github_cfg();
    assert_eq!(
        github_endpoint(&c, "pics/markd/a.png"),
        "https://api.github.com/repos/whboy10000/oss/contents/pics/markd/a.png"
    );
    assert_eq!(
        github_public_url(&c, "pics/markd/a.png"),
        "https://raw.githubusercontent.com/whboy10000/oss/master/pics/markd/a.png"
    );
    let mut c = github_cfg();
    c.public_base = "https://cdn.example.com/pics/".into();
    assert_eq!(
        github_public_url(&c, "pics/markd/a.png"),
        "https://cdn.example.com/pics/pics/markd/a.png"
    );
}

/// 开了 jsDelivr 加速：链接改成 cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>，
/// 上传接口回的 download_url（raw.githubusercontent.com）不能再盖过它；
/// 自定义访问前缀 public_base 优先级仍然最高；关掉开关保持原样。
#[test]
fn github_jsdelivr_switch_rewrites_public_url() {
    let mut c = github_cfg();
    c.branch = "main".into();
    c.github_jsdelivr = true;
    assert_eq!(
        github_jsdelivr_url(&c, "pics/markd/a.png"),
        "https://cdn.jsdelivr.net/gh/whboy10000/oss@main/pics/markd/a.png"
    );
    assert_eq!(
        github_public_url(&c, "pics/markd/a.png"),
        "https://cdn.jsdelivr.net/gh/whboy10000/oss@main/pics/markd/a.png"
    );
    let body = r#"{"content":{"download_url":"https://raw.githubusercontent.com/whboy10000/oss/main/pics/a.png"}}"#;
    assert_eq!(
        github_url(&c, "pics/a.png", body),
        "https://cdn.jsdelivr.net/gh/whboy10000/oss@main/pics/a.png",
        "接口回的 download_url 是 raw 域名，不能盖过 jsDelivr 加速"
    );
    // 自定义访问前缀优先于 jsDelivr。
    c.public_base = "https://cdn.example.com".into();
    assert_eq!(
        github_url(&c, "pics/a.png", body),
        "https://cdn.example.com/pics/a.png"
    );
    // 关掉开关：保持原行为（优先 download_url，缺失回落到 raw.githubusercontent.com）。
    let mut off = github_cfg();
    off.github_jsdelivr = false;
    assert_eq!(
        github_url(&off, "pics/a.png", body),
        "https://raw.githubusercontent.com/whboy10000/oss/main/pics/a.png"
    );
}

/// 配置里的开关要能带进后台线程用的 ImageHostConfig。
#[test]
fn from_config_carries_github_jsdelivr_switch() {
    let mut raw = crate::workspace::Config::default();
    raw.image_host = ImageHostKind::Github;
    raw.image_host_github_jsdelivr = true;
    let h = ImageHostConfig::from_config(&raw);
    assert!(h.github_jsdelivr);
    raw.image_host_github_jsdelivr = false;
    assert!(!ImageHostConfig::from_config(&raw).github_jsdelivr);
}

/// 配置文件里的 `"github"` 要能读回来并写回原样。
#[test]
fn github_kind_round_trips_through_serde() {
    assert_eq!(
        serde_json::from_str::<ImageHostKind>("\"github\"").unwrap(),
        ImageHostKind::Github
    );
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Github).unwrap(),
        "\"github\""
    );
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Github));
    assert_eq!(ImageHostKind::Github.label(), "GitHub 仓库");
}

/// GitHub 缺令牌时要说清楚需要什么权限。
#[test]
fn github_validation_mentions_contents_permission() {
    let mut c = github_cfg();
    assert!(c.validate().is_ok());
    c.token.clear();
    let e = c.validate().unwrap_err();
    assert!(e.contains("GitHub") && e.contains("Contents"), "{e}");
    c.token = "token".into();
    c.owner.clear();
    assert!(c.validate().unwrap_err().contains("GitHub"));
}

/// OSS V1 签名：待签字符串的排布 + 已知答案（另一套实现独立算出）。
#[test]
fn v1_signature_matches_known_answers() {
    let sts = v1_string_to_sign(
        "PUT",
        "",
        "image/png",
        "Sat, 21 Nov 2026 06:13:09 GMT",
        "my-bucket",
        "markd/pics/shot.png",
    );
    let want = [
        "PUT",
        "",
        "image/png",
        "Sat, 21 Nov 2026 06:13:09 GMT",
        "/my-bucket/markd/pics/shot.png",
    ]
    .join("\n");
    assert_eq!(sts, want);
    assert_eq!(
        v1_signature("testsecret", &sts).unwrap(),
        "PrzEDqP89Mkj5cujCzh0aFFK8m4="
    );
    assert_eq!(
        v1_signature("nvSeEdI1rOantHktXzBcxdWHG13rLB", &sts).unwrap(),
        "wdRTdAy/ACtQLxoMdtRxYcy7Vds="
    );
    // 换 secret / 换内容排布都必须换签名（防「签了个常量的假绿」）。
    assert_ne!(
        v1_signature("other-secret", &sts).unwrap(),
        v1_signature("testsecret", &sts).unwrap()
    );
    let sts2 = v1_string_to_sign(
        "PUT",
        "hCga7mHbGv0F3A4B5C6D7E==",
        "image/jpeg",
        "Tue, 09 Dec 2025 10:20:30 GMT",
        "b",
        "k.jpg",
    );
    assert_eq!(
        v1_signature("testsecret", &sts2).unwrap(),
        "G1lI8zBO3nP34yPu8yTMl8VzFiw="
    );
}

/// `Date` 头必须是英文 RFC1123 GMT，且按 UTC 计。
#[test]
fn oss_date_is_rfc1123_gmt() {
    let t = chrono::DateTime::parse_from_rfc3339("2026-11-21T06:13:09Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!(v1_date(t), "Sat, 21 Nov 2026 06:13:09 GMT");
    let t2 = chrono::DateTime::parse_from_rfc3339("2025-12-09T10:20:30+08:00")
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!(v1_date(t2), "Tue, 09 Dec 2025 02:20:30 GMT", "要转成 UTC");
    assert_eq!(v1_now_date().len(), 29, "定长 29：{}", v1_now_date());
}

/// 写入打桶的 endpoint，链接才走自定义域名。
#[test]
fn oss_urls_separate_write_endpoint_and_public_base() {
    let c = oss_cfg();
    assert_eq!(oss_host(&c), "my-bucket.oss-cn-shanghai.aliyuncs.com");
    assert_eq!(
        oss_put_url(&c, "markd/pics/shot.png"),
        "https://my-bucket.oss-cn-shanghai.aliyuncs.com/markd/pics/shot.png"
    );
    assert_eq!(
        oss_public_url(&c, "markd/pics/shot.png"),
        "https://my-bucket.oss-cn-shanghai.aliyuncs.com/markd/pics/shot.png"
    );
    // 设了 CDN 前缀：链接换域名，写入地址不动；没写协议时补 https。
    let mut cdn = oss_cfg();
    cdn.public_base = "img.example.com/".into();
    assert_eq!(
        oss_public_url(&cdn, "markd/pics/shot.png"),
        "https://img.example.com/markd/pics/shot.png"
    );
    assert_eq!(
        oss_put_url(&cdn, "markd/pics/shot.png"),
        "https://my-bucket.oss-cn-shanghai.aliyuncs.com/markd/pics/shot.png"
    );
    cdn.public_base = "https://img.example.com".into();
    assert_eq!(
        oss_public_url(&cdn, "a.png"),
        "https://img.example.com/a.png"
    );
}

/// Content-Type 参与签名，按扩展名给；未知扩展名退回 octet-stream。
#[test]
fn content_type_by_ext_follows_extension() {
    assert_eq!(content_type_by_ext("a/b.PNG"), "image/png");
    assert_eq!(content_type_by_ext("a/b.jpg"), "image/jpeg");
    assert_eq!(content_type_by_ext("a/b.jpeg"), "image/jpeg");
    assert_eq!(content_type_by_ext("a/b.gif"), "image/gif");
    assert_eq!(content_type_by_ext("a/b.webp"), "image/webp");
    assert_eq!(content_type_by_ext("a/b.bmp"), "application/octet-stream");
    assert_eq!(content_type_by_ext("noext"), "application/octet-stream");
}

/// 控制台写「华东2（上海）」，配置文件里要的是 `oss-cn-shanghai`。
#[test]
fn oss_region_accepts_the_usual_spellings() {
    for input in [
        "oss-cn-shanghai",
        "  OSS-CN-Shanghai ",
        "cn-shanghai",
        "oss-cn-shanghai.aliyuncs.com",
        "https://oss-cn-shanghai.aliyuncs.com",
        "markd-markd.oss-cn-shanghai.aliyuncs.com",
        "华东2（上海）",
        "华东2(上海)",
    ] {
        assert_eq!(
            normalize_oss_region(input),
            "oss-cn-shanghai",
            "输入 {input}"
        );
    }
    assert_eq!(normalize_oss_region("华东1（杭州）"), "oss-cn-hangzhou");
    assert_eq!(normalize_oss_region("新加坡"), "oss-ap-southeast-1");
    assert_eq!(normalize_oss_region("华北2（北京）"), "oss-cn-beijing");
    // 空串交给 validate 报错；认不出的原样返回，不静默改写。
    assert_eq!(normalize_oss_region("   "), "");
    assert_eq!(normalize_oss_region("随便写的"), "随便写的");
}

/// OSS 必填项：桶、地域、两把 Key，缺哪个说哪个。
#[test]
fn oss_validation_lists_what_is_missing() {
    let mut c = oss_cfg();
    assert!(c.validate().is_ok());
    c.oss_bucket.clear();
    assert!(c.validate().unwrap_err().contains("存储空间"), "缺桶名");
    c.oss_bucket = "b".into();
    c.oss_region.clear();
    assert!(c.validate().unwrap_err().contains("地域"), "缺地域");
    c.oss_region = "oss-cn-shanghai".into();
    c.oss_access_key_secret.clear();
    let e = c.validate().unwrap_err();
    assert!(e.contains("AccessKey") && e.contains("Secret"), "{e}");
    // 仓库平台的必填项不该被 OSS 字段影响。
    let mut g = cfg();
    g.oss_bucket.clear();
    g.oss_access_key_id.clear();
    assert!(g.validate().is_ok(), "Gitee 不看 OSS 字段");
    g.kind = ImageHostKind::Oss;
    assert!(g.validate().is_err(), "切到 OSS 就要看 OSS 字段");
}

/// `"oss"` 这个配置值要能读写，且平台列表里有它。
#[test]
fn oss_kind_round_trips_through_serde() {
    assert_eq!(
        serde_json::from_str::<ImageHostKind>("\"oss\"").unwrap(),
        ImageHostKind::Oss
    );
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Oss).unwrap(),
        "\"oss\""
    );
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Oss));
    assert_eq!(ImageHostKind::Oss.label(), "阿里云 OSS");
}

/// 用户给的 OSS 保存路径整条展开（含中文原名与大小写扩展名）。
#[test]
fn object_path_follows_the_oss_template() {
    let t = fixed_time();
    let mut c = oss_cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这一串日期形态的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        oss_public_url(&c, &path),
        format!("https://my-bucket.oss-cn-shanghai.aliyuncs.com/{want}")
    );
}

/// 七牛配置：区域 z2、空间 markd-markd、访问域名与一对密钥。
fn qiniu_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Qiniu;
    c.token = String::new();
    c.qiniu_region = "z2".into();
    c.qiniu_bucket = "markd-markd".into();
    c.qiniu_access_key = "MY_ACCESS_KEY".into();
    c.qiniu_secret_key = "MY_SECRET_KEY".into();
    c.qiniu_domain = "img.example.com".into();
    c
}

/// 官方文档「上传凭证」页的完整示例：待签字符串是 encodedPutPolicy 本身，
/// 签名与凭证格式都由它决定。这里拿它当外部期望值，不看实现脸色。
#[test]
fn qiniu_token_matches_the_official_example() {
    let doc_policy = "{\"scope\":\"my-bucket:sunflower.jpg\",\"deadline\":1451491200,\"returnBody\":\"{\\\"name\\\":$(fname),\\\"size\\\":$(fsize),\\\"w\\\":$(imageInfo.width),\\\"h\\\":$(imageInfo.height),\\\"hash\\\":$(etag)}\"}";
    let doc_encoded_policy = "eyJzY29wZSI6Im15LWJ1Y2tldDpzdW5mbG93ZXIuanBnIiwiZGVhZGxpbmUiOjE0NTE0OTEyMDAsInJldHVybkJvZHkiOiJ7XCJuYW1lXCI6JChmbmFtZSksXCJzaXplXCI6JChmc2l6ZSksXCJ3XCI6JChpbWFnZUluZm8ud2lkdGgpLFwiaFwiOiQoaW1hZ2VJbmZvLmhlaWdodCksXCJoYXNoXCI6JChldGFnKX0ifQ==";
    let doc_sign = "wQ4ofysef1R7IKnrziqtomqyDvI=";
    // 待签字符串就是 URL 安全 Base64（带 = 填充）后的上传策略。
    assert_eq!(urlsafe_base64(doc_policy.as_bytes()), doc_encoded_policy);
    // 字母表必须是 `-`/`_` 那一套：`+`/`/` 会被服务端当成别的东西。
    assert_eq!(
        urlsafe_base64(&[0x00, 0xff, 0xf0, 0x0f, 0xff, 0xff]),
        "AP_wD___"
    );
    assert_eq!(
        qiniu_sign("MY_SECRET_KEY", doc_encoded_policy).unwrap(),
        doc_sign
    );
    assert_eq!(
        qiniu_upload_token("MY_ACCESS_KEY", "MY_SECRET_KEY", doc_policy).unwrap(),
        format!("MY_ACCESS_KEY:{doc_sign}:{doc_encoded_policy}")
    );
    // 换任意一个字节都要改签名（scope 里的对象名不是摆设）。
    let other = qiniu_put_policy("my-bucket", "other.png", 1451491200);
    assert_ne!(
        qiniu_upload_token("MY_ACCESS_KEY", "MY_SECRET_KEY", &other).unwrap(),
        qiniu_upload_token("MY_ACCESS_KEY", "MY_SECRET_KEY", doc_policy).unwrap()
    );
}

/// 上传策略是紧凑 JSON（七牛不接受多余空格换行），scope 为 `桶:对象名`。
#[test]
fn qiniu_put_policy_is_compact_json() {
    assert_eq!(
        qiniu_put_policy("markd-markd", "markd/2026/11/a.png", 1795249153),
        "{\"scope\":\"markd-markd:markd/2026/11/a.png\",\"deadline\":1795249153}"
    );
    // 桶名/对象名里出现引号或反斜杠要转义，否则 JSON 直接被掰坏。
    assert_eq!(
        qiniu_put_policy("a\"b", "c\\d.png", 1),
        "{\"scope\":\"a\\\"b:c\\\\d.png\",\"deadline\":1}"
    );
    assert!(serde_json::from_str::<serde_json::Value>(&qiniu_put_policy("b", "k", 9)).is_ok());
}

/// 区域写法归一：控制台中文、大区简写、上传/管理域名都能认。
#[test]
fn normalize_qiniu_region_accepts_console_names_and_hosts() {
    for raw in [
        "z2",
        " Z2 ",
        "华南-广东",
        "华南（广东）",
        "华南",
        "广东",
        "up-z2.qiniup.com",
        "https://up-z2.qiniup.com/",
        "rs-z2.qiniuapi.com",
        "s3-z2.qiniucs.com",
    ] {
        assert_eq!(normalize_qiniu_region(raw), "z2", "{raw} 应归一成 z2");
    }
    assert_eq!(normalize_qiniu_region("华东-浙江"), "z0");
    assert_eq!(normalize_qiniu_region("华东-浙江2"), "cn-east-2");
    assert_eq!(normalize_qiniu_region("华北-河北"), "z1");
    assert_eq!(normalize_qiniu_region("北美-洛杉矶"), "na0");
    assert_eq!(normalize_qiniu_region("亚太-新加坡"), "as0");
    assert_eq!(normalize_qiniu_region("河内"), "ap-southeast-2");
    assert_eq!(normalize_qiniu_region(""), "");
    // 认不出来的原样留着：错误里能看见用户到底填了什么。
    assert_eq!(normalize_qiniu_region("火星-奥林帕斯"), "火星-奥林帕斯");
}

#[test]
fn qiniu_upload_host_is_built_from_region() {
    assert_eq!(qiniu_upload_host("z2"), "up-z2.qiniup.com");
    assert_eq!(qiniu_upload_host(" as0 "), "up-as0.qiniup.com");
    // 直接构造 ImageHostConfig（不经 from_config）时填中文区域也要拼得出域名，
    // 实跑抓到过拼成 `up-华南-广东.qiniup.com` 的坑。
    assert_eq!(qiniu_upload_host("华南-广东"), "up-z2.qiniup.com");
    assert_eq!(qiniu_upload_host("华南-广东"), qiniu_upload_host("z2"));
}

/// 写进文档的地址：七牛不能从桶名推域名，所以按填的域名拼，
/// 并按实测结论决定默认 scheme（测试域名没有 HTTPS 证书）。
#[test]
fn qiniu_url_follows_the_domain_kind() {
    let c = qiniu_cfg();
    assert_eq!(
        c.qiniu_url("markd/a.png"),
        "https://img.example.com/markd/a.png"
    );
    // 实测 `*.hn-bkt.clouddn.com` 测试域名 https 回 421、http 回 200。
    let mut test_domain = qiniu_cfg();
    test_domain.qiniu_domain = "touadcd4p.hn-bkt.clouddn.com".into();
    assert_eq!(
        test_domain.qiniu_url("markd/a.png"),
        "http://touadcd4p.hn-bkt.clouddn.com/markd/a.png"
    );
    // 自己写了 scheme 就照用；末尾多余的 / 吃掉。
    let mut explicit = qiniu_cfg();
    explicit.qiniu_domain = "http://img.example.com/".into();
    assert_eq!(explicit.qiniu_url("a.png"), "http://img.example.com/a.png");
    // 没填七牛域名时退回通用的自定义访问前缀。
    let mut fallback = qiniu_cfg();
    fallback.qiniu_domain = String::new();
    fallback.public_base = "https://cdn.example.com/x/".into();
    assert_eq!(
        fallback.qiniu_url("a.png"),
        "https://cdn.example.com/x/a.png"
    );
    // 两个都没有：validate() 会拦住，这里只确认不 panic。
    let mut none = qiniu_cfg();
    none.qiniu_domain = String::new();
    none.public_base = String::new();
    assert_eq!(none.qiniu_url("a.png"), "");
    assert!(none.validate().is_err());
}

/// 表单体：key、token、file 三段，二进制内容原样夹在中间。
#[test]
fn qiniu_form_body_is_a_valid_multipart() {
    let bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x00, 0xFF, b'\r', b'\n', 0x1A];
    let body = qiniu_form_body(
        "----markdBndqiniu",
        "markd/a.png",
        "AK:SIG:POLICY",
        "a.png",
        "image/png",
        &bytes,
    );
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(text.starts_with("------markdBndqiniu\r\n"), "{text}");
    assert!(text.contains("Content-Disposition: form-data; name=\"key\"\r\n\r\nmarkd/a.png\r\n"));
    assert!(
        text.contains("Content-Disposition: form-data; name=\"token\"\r\n\r\nAK:SIG:POLICY\r\n")
    );
    assert!(text.contains("name=\"file\"; filename=\"a.png\""));
    assert!(text.contains("Content-Type: image/png\r\n\r\n"));
    // 收尾是 `--` + 分隔符 + `--`，即六条横线开头、两条结尾。
    assert!(text.ends_with("\r\n------markdBndqiniu--\r\n"), "{text}");
    // 文件字节必须一个不少、一个不改地在文件头之后。
    let at = body
        .windows(bytes.len())
        .position(|w| w == bytes)
        .expect("文件内容没进表单体");
    assert_eq!(&body[at..at + bytes.len()], bytes.as_slice());
}

/// `filename` 只是给人看的，仍要把能破坏头部的字符去掉。
#[test]
fn qiniu_file_name_drops_header_breaking_chars() {
    assert_eq!(qiniu_file_name("markd/2026/a b.png"), "a b.png");
    // 引号与反斜杠会破坏 multipart 头部，必须去掉。
    assert_eq!(qiniu_file_name("dir/we\"ird\\a.png"), "weirda.png");
    // 控制字符同理（名字里不该有换行）。
    assert_eq!(qiniu_file_name("dir/x\ny\rz.png"), "xyz.png");
}

/// 分隔符撞进文件内容会把请求体截断——撞上就换一个。
#[test]
fn qiniu_boundary_avoids_colliding_content() {
    let primary = "----markda1b2c3qiniu";
    let evil = format!("prefix{primary}suffix").into_bytes();
    let got = boundary_for("a1b2c3", &evil);
    assert_eq!(got, "----markda1b2c3-1qiniu");
    assert!(!evil.windows(got.len()).any(|w| w == got.as_bytes()));
    // 普通图片内容不会触发重试，前缀固定便于人读。
    let clean = boundary_for("a1b2c3", b"\x89PNG\r\n\x1a\n");
    assert_eq!(clean, primary);
    // 短于分隔符的内容不能 panic。
    assert_eq!(boundary_for("x", b"ab"), "----markdxqiniu");
}

/// 七牛的错误正文里常常直接写着解法（实测选错区域时它点名正确域名）。
#[test]
fn qiniu_error_quotes_what_the_server_said() {
    let wrong_region =
        r#"{"error":"incorrect region, please use up-z2.qiniup.com, bucket is: markd-markd"}"#;
    let msg = qiniu_error(400, wrong_region);
    assert!(msg.contains("up-z2.qiniup.com"), "{msg}");
    assert!(msg.contains("改成"), "{msg}");
    let bad_token = qiniu_error(401, r#"{"error":"bad token"}"#);
    assert!(bad_token.contains("HTTP 401"), "{bad_token}");
    assert!(bad_token.contains("SecretKey"), "{bad_token}");
    assert!(bad_token.contains("bad token"), "{bad_token}");
    // 没有正文时不能冒出空的「七牛说：」。
    let empty = qiniu_error(599, "");
    assert!(!empty.contains("七牛说"), "{empty}");
    assert!(empty.contains("HTTP 599"), "{empty}");
    // 非 JSON 正文（反向代理的 HTML 页）只带一小段，不刷屏。
    let html = qiniu_error(502, &format!("<html>{}</html>", "x".repeat(500)));
    assert!(html.contains("<html>"), "{html}");
    assert!(
        html.chars().count() < 400,
        "错误正文没截断：{}",
        html.chars().count()
    );
}

/// 七牛的必填项逐个点名，别让用户猜是哪一格空了。
#[test]
fn qiniu_validate_names_the_missing_field() {
    let mut c = qiniu_cfg();
    assert!(c.validate().is_ok(), "{:?}", c.validate());
    c.qiniu_bucket = " ".into();
    assert!(
        c.validate().unwrap_err().contains("空间名称"),
        "{:?}",
        c.validate()
    );
    c = qiniu_cfg();
    c.qiniu_region = String::new();
    assert!(
        c.validate().unwrap_err().contains("区域"),
        "{:?}",
        c.validate()
    );
    c = qiniu_cfg();
    c.qiniu_secret_key = String::new();
    assert!(
        c.validate().unwrap_err().contains("SecretKey"),
        "{:?}",
        c.validate()
    );
    c = qiniu_cfg();
    c.qiniu_domain = String::new();
    assert!(
        c.validate().unwrap_err().contains("访问域名"),
        "{:?}",
        c.validate()
    );
    // 区域写错要当场点出来，并且告诉用户能填什么（别等网络请求拼出个非法域名）。
    c = qiniu_cfg();
    c.qiniu_region = "火星-奥林帕斯".into();
    let err = c.validate().unwrap_err();
    assert!(err.contains("认不出来"), "{err}");
    assert!(
        err.contains("华南-广东（z2）"),
        "错误里要列出可填的区域：{err}"
    );
    // 控制台写法直接填进配置也算合法（归一后是 z2）。
    c = qiniu_cfg();
    c.qiniu_region = "华南-广东".into();
    assert!(c.validate().is_ok(), "{:?}", c.validate());
    // 仓库类平台仍要令牌，七牛不要（签名用的是 AK/SK，不是 token）。
    c = qiniu_cfg();
    assert!(c.token.is_empty() && c.validate().is_ok());
}

#[test]
fn qiniu_kind_is_a_platform_of_its_own() {
    assert_eq!(
        serde_json::from_str::<ImageHostKind>("\"qiniu\"").unwrap(),
        ImageHostKind::Qiniu
    );
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Qiniu).unwrap(),
        "\"qiniu\""
    );
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Qiniu));
    assert_eq!(ImageHostKind::Qiniu.label(), "七牛云 Kodo");
    assert_eq!(ImageHostKind::Qiniu.platform_name(), "七牛云");
    assert!(ImageHostKind::Qiniu.is_enabled());
}

/// 用户给的七牛保存路径整条展开，并拼成 http 的测试域名地址。
#[test]
fn qiniu_path_and_url_follow_the_template() {
    let t = fixed_time();
    let mut c = qiniu_cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    c.qiniu_domain = "touadcd4p.hn-bkt.clouddn.com".into();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这一串日期形态的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        c.qiniu_url(&path),
        format!("http://touadcd4p.hn-bkt.clouddn.com/{want}")
    );
}

/// 火山 TOS 测试用的合成凭据——不是真密钥，只是让签名结果可复算。
const VOLC_AK: &str = "AKLTtest0000000000000";
const VOLC_SK: &str = "test-secret-key-0123456789";

fn volc_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Volcengine;
    c.token = String::new();
    c.volc_region = "cn-beijing".into();
    c.volc_bucket = "markd-test".into();
    c.volc_access_key_id = VOLC_AK.into();
    c.volc_secret_access_key = VOLC_SK.into();
    c
}

/// 整条 V4 签名链与火山引擎官方 Python SDK（tos v2.9.3 的 `Auth.sign_request`）
/// 逐字节对齐：体摘要 → 规范请求 → 待签字符串 → 派生密钥 → 签名 → Authorization 头。
/// 定值用合成密钥离线生成，不是从本产品代码里抄回来的。
/// 对象名刻意不带形如日期的串，免得任何一层把 `/` 显示成别的样子后抄错期望值。
#[test]
fn volc_signature_matches_the_official_sdk() {
    let mut body: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    body.extend_from_slice(b"hello markd");
    let psha = sha256_hex(&body);
    assert_eq!(
        psha,
        "ae577d84eea9548402cc1283546032bf86477b7358735de015f098bcc1b1df42"
    );
    let host = "markd-test.tos-cn-beijing.volces.com";
    let mut headers = vec![
        ("content-type".to_string(), "image/png".to_string()),
        ("host".to_string(), host.to_string()),
        ("x-tos-content-sha256".to_string(), psha.clone()),
        ("x-tos-date".to_string(), "20261121T090000Z".to_string()),
    ];
    headers.sort();
    let canonical = volc_canonical_request("PUT", "/markd/tostest/shot_a.png", &headers, &psha);
    assert_eq!(
        canonical,
        "PUT\n/markd/tostest/shot_a.png\n\ncontent-type:image/png\nhost:markd-test.tos-cn-beijing.volces.com\nx-tos-content-sha256:ae577d84eea9548402cc1283546032bf86477b7358735de015f098bcc1b1df42\nx-tos-date:20261121T090000Z\n\ncontent-type;host;x-tos-content-sha256;x-tos-date\nae577d84eea9548402cc1283546032bf86477b7358735de015f098bcc1b1df42"
    );
    assert_eq!(
        volc_string_to_sign(&canonical, "20261121T090000Z", "20261121", "cn-beijing"),
        "TOS4-HMAC-SHA256\n20261121T090000Z\n20261121/cn-beijing/tos/request\na8e7d6705ef076d85579fa282ee32f0569e19350a50bae4a859091de0c26962f"
    );
    assert_eq!(
        volc_signing_key(VOLC_SK, "20261121", "cn-beijing")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        "dbe5d75031d30d28bc774143d750f9b07571e98ba1dcfa47457678254ea3fc4c"
    );
    let auth = volc_authorization(
        VOLC_AK,
        VOLC_SK,
        "cn-beijing",
        "20261121T090000Z",
        "20261121",
        "content-type;host;x-tos-content-sha256;x-tos-date",
        &canonical,
    );
    assert_eq!(
        auth,
        "TOS4-HMAC-SHA256 Credential=AKLTtest0000000000000/20261121/cn-beijing/tos/request, SignedHeaders=content-type;host;x-tos-content-sha256;x-tos-date, Signature=e0daf167555764227e2e238afb55e73a559ac7ba197392b4ff2693bd2b7af17f"
    );
    // 三段之间是「逗号 + 空格」，和官方 Python SDK 一字不差。
    // 实测：漏掉空格，火山直接报 InvalidAccessKeyId（说密钥不存在），而不是报签名错。
    assert!(auth.contains("request, SignedHeaders="), "{auth}");
    assert!(auth.contains(", Signature="), "{auth}");
    // 换一个字节签名整个变掉，说明体摘要真的进了签名链。
    let mut other = body.clone();
    other[0] ^= 0x01;
    let other_sha = sha256_hex(&other);
    assert_ne!(other_sha, psha);
    assert_ne!(
        volc_canonical_request("PUT", "/markd/tostest/shot_a.png", &headers, &other_sha),
        canonical
    );
}

/// 体摘要与百分号编码用公开定值钉住（空串的 SHA-256 是行业定值）。
#[test]
fn volc_hash_and_uri_encoding_are_the_documented_ones() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(uri_encode("/a b/c.png", false), "/a%20b/c.png");
    assert_eq!(uri_encode("/a b/c.png", true), "%2Fa%20b%2Fc.png");
    assert_eq!(
        uri_encode("目录/图 1.png", false),
        "%E7%9B%AE%E5%BD%95/%E5%9B%BE%201.png"
    );
    // 未保留集是字母数字与 - _ . ~
    assert_eq!(uri_encode("aZ0-_.~!'", false), "aZ0-_.~%21%27");
    // 头部值参与签名前压掉连续空白。
    assert_eq!(volc_header_value("  image/png   x "), "image/png x");
}

/// 地域归一：ID、控制台中文、原生域名、S3 兼容域名、桶的三级域名都要认。
#[test]
fn normalize_volc_region_accepts_console_names_and_domains() {
    for raw in [
        "cn-beijing",
        " CN-Beijing ",
        "华北2（北京）",
        "北京",
        "tos-cn-beijing.volces.com",
        "https://tos-cn-beijing.volces.com/",
        "markd-markd.tos-cn-beijing.volces.com",
        "tos-s3-cn-beijing.volces.com",
    ] {
        assert_eq!(
            normalize_volc_region(raw),
            "cn-beijing",
            "{raw} 应归一成 cn-beijing"
        );
    }
    assert_eq!(normalize_volc_region("华东2（上海）"), "cn-shanghai");
    assert_eq!(normalize_volc_region("华南1（广州）"), "cn-guangzhou");
    assert_eq!(normalize_volc_region("新加坡"), "ap-southeast-1");
    assert_eq!(normalize_volc_region(""), "");
    assert_eq!(normalize_volc_region("火星-奥林帕斯"), "火星-奥林帕斯");
}

/// 陌生但形如 `xx-yyyy` 的地域放行（火山新开区不该被 Markd 卡住）；
/// 中文没映射上、明显不是 ID 的才报错，并把认得的地域列出来。
#[test]
fn check_volc_region_is_permissive_on_ids_strict_on_garbage() {
    assert!(check_volc_region("cn-beijing").is_ok());
    assert!(
        check_volc_region("sa-east-1").is_ok(),
        "没实测过但像 ID 的要放行"
    );
    let err = check_volc_region("北京北京市").unwrap_err();
    assert!(err.contains("认不出来"), "{err}");
    assert!(err.contains("cn-beijing"), "错误里要列出可填的地域：{err}");
    assert!(check_volc_region("").unwrap_err().contains("cn-beijing"));
    assert!(check_volc_region("-cn-beijing").is_err());
    assert!(check_volc_region("cnbeijing").is_err());
}

#[test]
fn volc_host_and_public_url_follow_bucket_and_region() {
    let c = volc_cfg();
    assert_eq!(volc_host(&c), "markd-test.tos-cn-beijing.volces.com");
    assert_eq!(
        volc_public_url(&c, "markd/a.png"),
        "https://markd-test.tos-cn-beijing.volces.com/markd/a.png"
    );
    // 直接构造配置（绕过 from_config）时填中文地域也要拼得出域名。
    let mut zh = volc_cfg();
    zh.volc_region = "华北2（北京）".into();
    assert_eq!(volc_host(&zh), "markd-test.tos-cn-beijing.volces.com");
    // 设了 CDN 前缀只改文档里的链接，写入端点不变。
    let mut cdn = volc_cfg();
    cdn.public_base = "img.example.com/".into();
    assert_eq!(
        volc_public_url(&cdn, "markd/a.png"),
        "https://img.example.com/markd/a.png"
    );
    assert_eq!(volc_host(&cdn), "markd-test.tos-cn-beijing.volces.com");
}

/// TOS 的错误正文是 JSON，`Code` 比状态码有用得多，逐条翻成中文。
#[test]
fn volc_error_translates_the_measured_codes() {
    let ak_missing = r#"{"Code":"InvalidAccessKeyId","Message":"The Access Key Id you provided does not exist in our records.","EC":"0002-00000020"}"#;
    let msg = volc_error(403, ak_missing);
    assert!(msg.contains("查不到这个 AccessKey"), "{msg}");
    assert!(msg.contains("HTTP 403"), "{msg}");
    assert!(msg.contains("does not exist"), "火山原话要带出来：{msg}");
    // 注意：这条错误不一定真是密钥的问题——实测 Authorization 三段少个空格，
    // 火山也回 InvalidAccessKeyId 而不是 SignatureDoesNotMatch。所以别只让用户查密钥。
    assert!(volc_error(403, r#"{"Code":"SignatureDoesNotMatch"}"#).contains("Secret"));
    assert!(
        volc_error(403, r#"{"Code":"AccessDenied","Message":"Access Denied"}"#).contains("写权限")
    );
    assert!(
        volc_error(
            404,
            r#"{"Code":"NoSuchBucket","Message":"The specified bucket does not exist."}"#
        )
        .contains("存储桶")
    );
    // 实测：给原生端点发 AWS SigV4 就是回这条。
    let wrong_scheme = r#"{"Code":"InvalidArgument","Message":"Unsupported Authorization Type"}"#;
    assert!(volc_error(400, wrong_scheme).contains("TOS4-HMAC-SHA256"));
    // 认不出的 Code 也要报得出来，不能沉默。
    let odd = volc_error(500, r#"{"Code":"InternalError","Message":"boom"}"#);
    assert!(odd.contains("InternalError"), "{odd}");
    // 非 JSON 正文（网关 HTML）截断后带上。
    let html = volc_error(502, &format!("<html>{}</html>", "x".repeat(500)));
    assert!(html.contains("<html>"), "{html}");
    assert!(
        html.chars().count() < 400,
        "正文没截断：{}",
        html.chars().count()
    );
}

/// 必填项逐个点名；地域写成中文没映射上时要在校验里拦住。
#[test]
fn volc_validate_names_the_missing_field() {
    let mut c = volc_cfg();
    assert!(c.validate().is_ok(), "{:?}", c.validate());
    c.volc_bucket = " ".into();
    assert!(
        c.validate().unwrap_err().contains("存储桶"),
        "{:?}",
        c.validate()
    );
    c = volc_cfg();
    c.volc_region = String::new();
    assert!(
        c.validate().unwrap_err().contains("地域"),
        "{:?}",
        c.validate()
    );
    c = volc_cfg();
    c.volc_region = "北京北京市".into();
    assert!(
        c.validate().unwrap_err().contains("认不出来"),
        "{:?}",
        c.validate()
    );
    c = volc_cfg();
    c.volc_secret_access_key = String::new();
    assert!(
        c.validate().unwrap_err().contains("Secret Access Key"),
        "{:?}",
        c.validate()
    );
    // 火山不要仓库令牌：token 空着也要通过（防仓库平台的检查漏进来）。
    c = volc_cfg();
    assert!(c.token.is_empty() && c.validate().is_ok());
}

#[test]
fn volc_kind_is_a_platform_of_its_own() {
    assert_eq!(
        serde_json::from_str::<ImageHostKind>(r#""volcengine""#).unwrap(),
        ImageHostKind::Volcengine
    );
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Volcengine).unwrap(),
        r#""volcengine""#
    );
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Volcengine));
    assert_eq!(ImageHostKind::Volcengine.label(), "火山引擎 TOS");
    assert_eq!(ImageHostKind::Volcengine.platform_name(), "火山引擎");
    assert!(ImageHostKind::Volcengine.is_enabled());
}

/// 保存路径模板 + 桶域名拼成最终链接（用户给的那条模板整条展开）。
#[test]
fn volc_path_and_url_follow_the_template() {
    let t = fixed_time();
    let mut c = volc_cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这一串日期形态的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        volc_public_url(&c, &path),
        format!("https://markd-test.tos-cn-beijing.volces.com/{want}")
    );
    // 对象名要进 URL 路径，也要进规范请求，两处编码必须一致。
    assert_eq!(uri_encode(&format!("/{path}"), false), format!("/{path}"));
}

// -------------------------------------------------------------- 百度智能云 BOS

const BOS_AK: &str = "ALTAKtesttesttesttesttest0";
const BOS_SK: &str = "0123456789abcdef0123456789abcdef";
/// 官方 SDK 定值对应的那个 UTC 时间（epoch 1795250000）。
const BOS_TIME: &str = "2026-11-21T08:33:20Z";

fn bos_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Baidu;
    c.token = String::new();
    c.bos_region = "bj".into();
    c.bos_bucket = "markd-test".into();
    c.bos_access_key_id = BOS_AK.into();
    c.bos_secret_access_key = BOS_SK.into();
    c
}

/// 整条 bce-auth-v1 签名链与百度官方 Python SDK（bce-python-sdk 的 `bce_v1_signer.sign`）
/// 逐字节对齐：信任状 → 两段式密钥 → 规范化头 → 待签字符串 → 签名 → Authorization。
/// 定值是离线跑官方 SDK 生成的合成密钥，不是从本产品代码回抄的。
#[test]
fn bos_signature_matches_the_official_sdk() {
    let headers = vec![
        ("content-length".to_string(), "70".to_string()),
        ("content-type".to_string(), "image/png".to_string()),
        ("host".to_string(), "markd-test.bj.bcebos.com".to_string()),
        ("x-bce-date".to_string(), BOS_TIME.to_string()),
    ];
    let ch = bos_canonical_headers(&headers);
    assert_eq!(
        ch,
        "content-length:70\ncontent-type:image%2Fpng\nhost:markd-test.bj.bcebos.com\nx-bce-date:2026-11-21T08%3A33%3A20Z"
    );
    // 实测要点：头值也要百分号编码，`image/png` 进签名是 `image%2Fpng`，
    // 时间里的冒号是 `%3A`。值不编码就签不上，光看文档很容易漏。
    assert!(ch.contains("image%2Fpng"), "头值没编码：{ch}");
    assert!(ch.contains("%3A33%3A20Z"), "时间没编码：{ch}");
    let info = bos_sign_key_info(BOS_AK, BOS_TIME, BOS_EXPIRATION_SECONDS);
    assert_eq!(
        info,
        "bce-auth-v1/ALTAKtesttesttesttesttest0/2026-11-21T08:33:20Z/1800"
    );
    let key = bos_sign_key(BOS_SK, &info);
    // 两段式密钥：第一步的 hex 字符串本身当第二步的密钥。
    assert_eq!(
        key,
        "b4f7042a1062d91d1675bf705fe3c84c610264150b030541c77d4774c0cada2f"
    );
    for (obj, want_uri, want_sts, want_auth) in [
        (
            "markd/kat/shot a#1.png",
            "/markd/kat/shot%20a%231.png",
            "PUT\n/markd/kat/shot%20a%231.png\n\ncontent-length:70\ncontent-type:image%2Fpng\nhost:markd-test.bj.bcebos.com\nx-bce-date:2026-11-21T08%3A33%3A20Z",
            "bce-auth-v1/ALTAKtesttesttesttesttest0/2026-11-21T08:33:20Z/1800//129c51a1f3a8ead6860f5fca5cf499d492ce347767b98144c03c9ca3cfb78db6",
        ),
        (
            "markd/kat/测试 图.png",
            "/markd/kat/%E6%B5%8B%E8%AF%95%20%E5%9B%BE.png",
            "PUT\n/markd/kat/%E6%B5%8B%E8%AF%95%20%E5%9B%BE.png\n\ncontent-length:70\ncontent-type:image%2Fpng\nhost:markd-test.bj.bcebos.com\nx-bce-date:2026-11-21T08%3A33%3A20Z",
            "bce-auth-v1/ALTAKtesttesttesttesttest0/2026-11-21T08:33:20Z/1800//188b7ae27b2f885cc35bfac7dd3c74047676c8489353f2031ba70b440e0db7a4",
        ),
    ] {
        assert_eq!(
            format!("/{}", uri_encode(obj, false)),
            want_uri,
            "对象名编码"
        );
        let sts = bos_string_to_sign("PUT", want_uri, &ch);
        assert_eq!(sts, want_sts, "待签字符串");
        assert_eq!(
            bos_authorization(&info, &key, &sts),
            want_auth,
            "Authorization"
        );
        // 信任状与签名之间是「//」：中间那段留空表示按服务端默认头集合算。
        assert!(
            want_auth.contains("/1800//"),
            "信任状分隔形态变了：{want_auth}"
        );
        // 签名头集合本身也钉住：漏掉 content-length 或 x-bce-date 都会签不上。
        let got = bos_signed_headers("markd-test.bj.bcebos.com", "image/png", 70, BOS_TIME);
        assert_eq!(got, headers, "签名头集合形态变了");
        // 空值的头不参与（官方规则如此，带上就签不上）。
        let mut with_empty = headers.clone();
        with_empty.push(("content-md5".to_string(), "  ".to_string()));
        assert_eq!(bos_canonical_headers(&with_empty), ch, "空值头不该进签名");
        // 规范 URI 与时间格式各钉一个定值，改错任何一处都会红。
        assert_eq!(
            bos_canonical_uri("markd/kat/shot a#1.png"),
            "/markd/kat/shot%20a%231.png"
        );
        let t = chrono::DateTime::parse_from_rfc3339("2026-11-21T08:33:20+00:00")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(bos_canonical_time(t), "2026-11-21T08:33:20Z");
        // 请求体长度进了签名链：多一个字节就是另一个签名。
        let mut other = headers.clone();
        other[0].1 = "71".to_string();
        assert_ne!(
            bos_string_to_sign("PUT", want_uri, &bos_canonical_headers(&other)),
            want_sts
        );
    }
}

/// 地域写法归一：ID、控制台全称、只写城市名、endpoint、桶的三级域名。
#[test]
fn bos_region_normalization_tolerates_console_spellings() {
    assert_eq!(normalize_bos_region("bj"), "bj");
    assert_eq!(normalize_bos_region("BJ"), "bj");
    assert_eq!(normalize_bos_region(" 华北-北京 "), "bj");
    assert_eq!(normalize_bos_region("北京"), "bj");
    assert_eq!(normalize_bos_region("bj.bcebos.com"), "bj");
    assert_eq!(normalize_bos_region("https://bj.bcebos.com"), "bj");
    assert_eq!(normalize_bos_region("markd-markd.bj.bcebos.com"), "bj");
    assert_eq!(normalize_bos_region("中国-香港"), "hkg");
    assert_eq!(normalize_bos_region("华中-武汉"), "fwh");
    assert_eq!(normalize_bos_region(""), "");
    // 认不出的原样返回，别静默改成某个默认地域。
    assert_eq!(normalize_bos_region("火星-奥林匹斯"), "火星-奥林匹斯");
    assert!(check_bos_region("bj").is_ok());
    // 文档没列但形如小写字母 ID 的放行（百度会开新区域）。
    assert!(check_bos_region("zz").is_ok());
    let err = check_bos_region("火星-奥林匹斯").unwrap_err();
    assert!(err.contains("华北-北京（bj）"), "要列出可用地域：{err}");
    assert!(check_bos_region("").unwrap_err().contains("请填写"));
}

/// 上传主机名与公网地址：桶 + 地域拼三级域名；设了自定义前缀就走前缀。
#[test]
fn bos_host_and_public_url_follow_bucket_and_region() {
    let c = bos_cfg();
    assert_eq!(bos_host(&c), "markd-test.bj.bcebos.com");
    assert_eq!(
        bos_public_url(&c, "markd/kat/a.png"),
        "https://markd-test.bj.bcebos.com/markd/kat/a.png"
    );
    let mut cdn = bos_cfg();
    cdn.public_base = "img.example.com".into();
    assert_eq!(
        bos_public_url(&cdn, "markd/kat/a.png"),
        "https://img.example.com/markd/kat/a.png"
    );
    let mut https = bos_cfg();
    https.public_base = "http://cdn.example.com/".into();
    assert_eq!(
        bos_public_url(&https, "a.png"),
        "http://cdn.example.com/a.png"
    );
}

/// 错误正文是 JSON（键名小写），实测到的 code 逐个翻中文并带出原话。
#[test]
fn bos_error_translates_the_measured_codes() {
    // 这条是实测拿到的原样正文（没带 x-bce-date 时百度就这么回）。
    let missing_date = r#"{"code":"MissingDateHeader","message":"Request must have a \"date\" or \"x-bce-date\" header.","requestId":"1cf9f9f5-5c41-4fcb-811c-5a7141ffa26f"}"#;
    let msg = bos_error(400, missing_date);
    assert!(msg.contains("HTTP 400"), "{msg}");
    assert!(msg.contains("x-bce-date"), "{msg}");
    assert!(msg.contains("date"), "百度原话要带出来：{msg}");
    assert!(
        bos_error(403, r#"{"code":"AccessDenied","message":"Access Denied."}"#).contains("公共读")
    );
    assert!(
        bos_error(
            403,
            r#"{"code":"SignatureDoesNotMatch","message":"bad signature"}"#
        )
        .contains("Secret Access Key")
    );
    assert!(bos_error(403, r#"{"code":"InvalidAccessKeyId"}"#).contains("AccessKey"));
    assert!(bos_error(404, r#"{"code":"NoSuchBucket"}"#).contains("存储桶"));
    assert!(bos_error(400, r#"{"code":"InvalidRequestRegion"}"#).contains("地域"));
    // 认不出的 code 也要报得出来。
    let odd = bos_error(500, r#"{"code":"InternalError","message":"boom"}"#);
    assert!(odd.contains("InternalError"), "{odd}");
    // 非 JSON 正文（网关 HTML）截一段带上，不留个光秃秃的状态码。
    let html = bos_error(502, &format!("<html>{}</html>", "x".repeat(500)));
    assert!(html.contains("<html>"), "{html}");
    assert!(
        html.chars().count() < 400,
        "正文没截断：{}",
        html.chars().count()
    );
}

/// 必填项逐个点名，顺序稳定：桶 → 地域 → 密钥对。
#[test]
fn bos_validate_names_the_missing_field() {
    let mut c = bos_cfg();
    assert!(c.validate().is_ok());
    c.bos_bucket = "  ".into();
    assert!(c.validate().unwrap_err().contains("存储桶名"));
    c.bos_bucket = "markd-test".into();
    c.bos_region = "火星-奥林匹斯".into();
    assert!(c.validate().unwrap_err().contains("认不出"));
    c.bos_region = "bj".into();
    c.bos_secret_access_key = String::new();
    assert!(c.validate().unwrap_err().contains("Secret Access Key"));
    c.bos_secret_access_key = BOS_SK.into();
    c.bos_access_key_id = String::new();
    assert!(c.validate().unwrap_err().contains("AccessKey"));
}

/// 新平台是独立一档：下拉八个选项、名字与 serde 取值都不跟别人串。
#[test]
fn bos_kind_is_a_platform_of_its_own() {
    assert_eq!(ImageHostKind::ALL.len(), 9);
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Baidu));
    assert_eq!(ImageHostKind::Baidu.label(), "百度智能云 BOS");
    assert_eq!(ImageHostKind::Baidu.platform_name(), "百度智能云");
    assert!(ImageHostKind::Baidu.is_enabled());
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Baidu).unwrap(),
        "\"baidu\""
    );
    assert_eq!(
        serde_json::from_str::<ImageHostKind>("\"baidu\"").unwrap(),
        ImageHostKind::Baidu
    );
    // 归一化只在 from_config 里做一次，地域写中文也该落到 bj。
    let mut raw = crate::workspace::Config::default();
    raw.image_host = ImageHostKind::Baidu;
    raw.image_host_bos_region = "华北-北京".into();
    raw.image_host_bos_bucket = "markd-markd".into();
    raw.image_host_bos_access_key = BOS_AK.into();
    raw.image_host_bos_secret_key = BOS_SK.into();
    let h = ImageHostConfig::from_config(&raw);
    assert_eq!(h.bos_region, "bj");
    assert_eq!(bos_host(&h), "markd-markd.bj.bcebos.com");
    h.validate().unwrap();
}

/// 保存路径模板与公网地址接得上；编码后的路径两处一致。
#[test]
fn bos_path_and_url_follow_the_template() {
    let mut c = bos_cfg();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    c.dir = String::new();
    let t = fixed_time();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这串日期样式的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        bos_public_url(&c, &path),
        format!("https://markd-test.bj.bcebos.com/{want}")
    );
    assert_eq!(uri_encode(&format!("/{path}"), false), format!("/{path}"));
}

// -------------------------------------------------------------- 华为云 OBS

const OBS_AK: &str = "HWUAKSYNTHETICKEY00000";
const OBS_SK: &str = "synthetic-secret-key-0123456789abcdef00";
/// 官方 SDK 定值对应的那个 GMT 时间。
const OBS_DATE: &str = "Sat, 21 Nov 2026 09:00:00 GMT";

fn obs_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Huawei;
    c.token = String::new();
    c.obs_region = "cn-east-3".into();
    c.obs_bucket = "markd-test".into();
    c.obs_access_key_id = OBS_AK.into();
    c.obs_secret_access_key = OBS_SK.into();
    c
}

/// V2 签名与华为官方 Python SDK（esdk-obs-python 的 `Authentication.doAuth`）逐字节对齐，
/// 定值用合成密钥与固定 Date 离线生成。顺带钉住「资源段用编码后的对象名」这条实测规则。
#[test]
fn obs_signature_matches_the_official_sdk() {
    let cases = [
        (
            "markd/probe/shot a#1.png",
            "PUT\n\nimage/png\nSat, 21 Nov 2026 09:00:00 GMT\n/markd-test/markd/probe/shot%20a%231.png",
            "OBS HWUAKSYNTHETICKEY00000:WVQ6sX3mYP4P58/M3VEGP58c+fo=",
        ),
        (
            "markd/probe/测试 图.png",
            "PUT\n\nimage/png\nSat, 21 Nov 2026 09:00:00 GMT\n/markd-test/markd/probe/%E6%B5%8B%E8%AF%95%20%E5%9B%BE.png",
            "OBS HWUAKSYNTHETICKEY00000:sW2KGeaV0ct2sKZMB/DI2YvApdA=",
        ),
    ];
    for (key, want_sts, want_auth) in cases {
        let sts = obs_string_to_sign("image/png", OBS_DATE, "markd-test", key);
        assert_eq!(sts, want_sts, "待签字符串");
        assert_eq!(
            obs_authorization(OBS_AK, &v1_signature(OBS_SK, &sts).unwrap()),
            want_auth,
            "Authorization"
        );
        // Content-MD5 那一行是空的，但换行占位必须在，缺了就整体错位。
        assert!(
            want_sts.starts_with("PUT\n\nimage/png\n"),
            "Content-MD5 占位缺失：{want_sts}"
        );
        // 对象名不编码就与官方 SDK 不同——带空格、# 或中文时实测签不上。
        let raw = v1_string_to_sign("PUT", "", "image/png", OBS_DATE, "markd-test", key);
        // 上面那条 obs_string_to_sign 必须与官方 SDK 一致，且与「不编码」的写法不同。
        assert_ne!(raw, want_sts, "资源段必须用编码后的对象名");
    }
    // 换一把秘密访问密钥就是另一个签名。
    assert_ne!(v1_signature("other-secret-key", "PUT\n\nimage/png\nSat, 21 Nov 2026 09:00:00 GMT\n/markd-test/markd/probe/shot%20a%231.png").unwrap(), "WVQ6sX3mYP4P58/M3VEGP58c+fo=");
}

/// GMT 时间格式：星期与月份用英文缩写，不受系统 locale 影响。
#[test]
fn obs_date_is_rfc1123_gmt() {
    let t = chrono::DateTime::parse_from_rfc3339("2026-11-21T09:00:00+00:00")
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!(v1_date(t), OBS_DATE);
}

/// 区域写法归一：编码、中文全称、只写「城市+序号」、endpoint、桶的三级域名。
/// 裸写「上海」「北京」不猜——两城各有多个区域编码，猜错会把桶拼到别区。
#[test]
fn obs_region_normalization_covers_spellings_without_guessing() {
    assert_eq!(normalize_obs_region("cn-east-3"), "cn-east-3");
    assert_eq!(normalize_obs_region("CN-East-3"), "cn-east-3");
    assert_eq!(normalize_obs_region(" 华东-上海一 "), "cn-east-3");
    assert_eq!(normalize_obs_region("上海一"), "cn-east-3");
    assert_eq!(
        normalize_obs_region("obs.cn-east-3.myhuaweicloud.com"),
        "cn-east-3"
    );
    assert_eq!(
        normalize_obs_region("https://obs.cn-east-3.myhuaweicloud.com"),
        "cn-east-3"
    );
    assert_eq!(
        normalize_obs_region("markd-markd.obs.cn-east-3.myhuaweicloud.com"),
        "cn-east-3"
    );
    assert_eq!(normalize_obs_region("华北-北京四"), "cn-north-4");
    assert_eq!(normalize_obs_region("西南-贵阳一"), "cn-southwest-2");
    // 有歧义的写法保持原样，由校验报错，不会静默挑一个区。
    assert_eq!(normalize_obs_region("上海"), "上海");
    assert_eq!(normalize_obs_region("北京"), "北京");
    assert_eq!(normalize_obs_region(""), "");
}

/// 表外但形状对的编码放行（华为还在开新区），认不出的要列出有中文全称的那些。
#[test]
fn obs_check_region_passes_shaped_ids_and_lists_named_ones() {
    assert!(check_obs_region("cn-east-3").is_ok());
    assert!(check_obs_region("ap-southeast-1").is_ok());
    assert!(check_obs_region("na-mexico-1").is_ok());
    assert!(check_obs_region("").unwrap_err().contains("请填写"));
    let err = check_obs_region("上海").unwrap_err();
    assert!(
        err.contains("华东-上海一（cn-east-3）"),
        "要列出有中文全称的区域：{err}"
    );
    assert!(
        err.contains("obs.<区域>.myhuaweicloud.com"),
        "要提示可以粘 endpoint：{err}"
    );
}

/// 上传主机名与公网地址：桶 + 区域拼三级域名；自定义前缀优先。
#[test]
fn obs_host_and_public_url_follow_bucket_and_region() {
    let c = obs_cfg();
    assert_eq!(obs_host(&c), "markd-test.obs.cn-east-3.myhuaweicloud.com");
    assert_eq!(
        obs_public_url(&c, "markd/kat/a.png"),
        "https://markd-test.obs.cn-east-3.myhuaweicloud.com/markd/kat/a.png"
    );
    let mut cdn = obs_cfg();
    cdn.public_base = "cdn.example.com/".into();
    assert_eq!(
        obs_public_url(&cdn, "a.png"),
        "https://cdn.example.com/a.png"
    );
    // 资源段与 URL 路径必须同一份编码，两处不一致就签不上；
    // 断言走 obs_string_to_sign（真正签名的那条），不要另写一份拼法。
    let key = "markd/kat/测试 图#1.png";
    let enc = obs_encoded_key(key);
    assert_eq!(
        obs_string_to_sign("image/png", OBS_DATE, "markd-test", key),
        format!("PUT\n\nimage/png\n{OBS_DATE}\n/markd-test/{enc}")
    );
    assert!(
        enc.contains("%E6%B5%8B%E8%AF%95"),
        "中文按 UTF-8 字节编码：{enc}"
    );
    assert!(
        enc.contains("%20") && enc.contains("%23"),
        "空格与 # 要编码：{enc}"
    );
    assert!(!enc.contains("%2F"), "目录分隔符保持原样：{enc}");
    // 桶名多粘了斜杠时，主机名与资源段必须一起剥掉，只剥一边就签不上。
    let mut sloppy = obs_cfg();
    sloppy.obs_bucket = " /markd-test/ ".into();
    assert_eq!(
        obs_host(&sloppy),
        "markd-test.obs.cn-east-3.myhuaweicloud.com"
    );
    assert_eq!(
        obs_string_to_sign("image/png", OBS_DATE, &sloppy.obs_bucket, "a.png"),
        format!("PUT\n\nimage/png\n{OBS_DATE}\n/markd-test/a.png")
    );
}

/// 错误正文是 XML（下面几条是实测抓回来的原样），按 Code 翻中文并带出华为原话。
#[test]
fn obs_error_translates_the_measured_codes() {
    let sig = "<Error><Code>SignatureDoesNotMatch</Code><Message>The request signature we calculated does not match the signature you provided. Check your key and signing method.</Message><RequestId>000001A1FD62E9628249C</RequestId></Error>";
    let msg = obs_error(403, sig);
    assert!(msg.contains("HTTP 403"), "{msg}");
    assert!(msg.contains("秘密访问密钥不对"), "{msg}");
    assert!(
        msg.contains("signature you provided"),
        "华为原话要带出来：{msg}"
    );
    // 实测：桶名对、区域错，也回 NoSuchBucket。
    let nb = "<Error><Code>NoSuchBucket</Code><Message>The specified bucket does not exist</Message></Error>";
    let m2 = obs_error(404, nb);
    assert!(m2.contains("桶不存在"), "{m2}");
    assert!(m2.contains("does not exist"), "{m2}");
    assert!(obs_error(403, "<Error><Code>AccessDenied</Code></Error>").contains("写权限"));
    assert!(obs_error(403, "<Error><Code>InvalidAccessKeyId</Code></Error>").contains("我的凭证"));
    assert!(obs_error(503, "<Error><Code>SlowDown</Code></Error>").contains("稍后重试"));
    let odd = obs_error(
        500,
        "<Error><Code>InternalError</Code><Message>boom</Message></Error>",
    );
    assert!(odd.contains("InternalError"), "{odd}");
    let html = obs_error(502, &format!("<html>{}</html>", "x".repeat(500)));
    assert!(html.contains("<html>"), "{html}");
    assert!(
        html.chars().count() < 400,
        "正文没截断：{}",
        html.chars().count()
    );
    assert_eq!(
        xml_tag(sig, "Code").as_deref(),
        Some("SignatureDoesNotMatch")
    );
    assert_eq!(xml_tag("没有标签", "Code"), None);
}

/// 必填项逐个点名：桶 → 区域 → 密钥对。
#[test]
fn obs_validate_names_the_missing_field() {
    let mut c = obs_cfg();
    assert!(c.validate().is_ok());
    c.obs_bucket = " ".into();
    assert!(c.validate().unwrap_err().contains("桶名"));
    c.obs_bucket = "markd-test".into();
    c.obs_region = "上海".into();
    assert!(c.validate().unwrap_err().contains("认不出"));
    c.obs_region = "cn-east-3".into();
    c.obs_secret_access_key = String::new();
    assert!(c.validate().unwrap_err().contains("秘密访问密钥"));
    c.obs_secret_access_key = OBS_SK.into();
    c.obs_access_key_id = String::new();
    assert!(c.validate().unwrap_err().contains("访问密钥 ID"));
}

/// 新平台是独立一档：下拉九个选项、配置里的平台取值是 `huawei`。
#[test]
fn obs_kind_is_a_platform_of_its_own() {
    assert_eq!(ImageHostKind::ALL.len(), 9);
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Huawei));
    assert_eq!(ImageHostKind::Huawei.label(), "华为云 OBS");
    assert_eq!(ImageHostKind::Huawei.platform_name(), "华为云");
    assert!(ImageHostKind::Huawei.is_enabled());
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Huawei).unwrap(),
        "\"huawei\""
    );
    assert_eq!(
        serde_json::from_str::<ImageHostKind>("\"huawei\"").unwrap(),
        ImageHostKind::Huawei
    );
    // from_config 负责归一中文区域，别指望每个调用方都自己记得归一。
    let mut raw = crate::workspace::Config::default();
    raw.image_host = ImageHostKind::Huawei;
    raw.image_host_obs_region = "华东-上海一".into();
    raw.image_host_obs_bucket = "markd-makrd".into();
    raw.image_host_obs_access_key = OBS_AK.into();
    raw.image_host_obs_secret_key = OBS_SK.into();
    let h = ImageHostConfig::from_config(&raw);
    assert_eq!(h.obs_region, "cn-east-3");
    assert_eq!(obs_host(&h), "markd-makrd.obs.cn-east-3.myhuaweicloud.com");
    h.validate().unwrap();
}

/// 保存路径模板、公网地址与资源段三处接得上。
#[test]
fn obs_path_and_url_follow_the_template() {
    let mut c = obs_cfg();
    c.dir = String::new();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    let t = fixed_time();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这串日期样式的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        obs_public_url(&c, &path),
        format!("https://markd-test.obs.cn-east-3.myhuaweicloud.com/{want}")
    );
    assert_eq!(
        obs_string_to_sign("image/png", OBS_DATE, "markd-test", &path),
        format!("PUT\n\nimage/png\n{OBS_DATE}\n/markd-test/{want}")
    );
}

// ── 腾讯云 COS ────────────────────────────────────────────────────────────

const COS_SID: &str = "AKIDSYNTHETICCOSKEY00000000000000";
const COS_SK: &str = "syntheticcossecretkey000000000000";
const COS_HOST: &str = "markd-1253518225.cos.ap-nanjing.myqcloud.com";
/// 官方 SDK 用 `{现在-60};{现在+10000}`，钉死 now=1763700000 时就是这一串。
const COS_SIGN_TIME: &str = "1763699940;1763710000";

fn cos_cfg() -> ImageHostConfig {
    let mut c = cfg();
    c.kind = ImageHostKind::Tencent;
    c.token = String::new();
    c.dir = String::new();
    c.cos_region = "ap-nanjing".into();
    c.cos_bucket = "markd-1253518225".into();
    c.cos_secret_id = COS_SID.into();
    c.cos_secret_key = COS_SK.into();
    c
}

/// v5 签名与腾讯官方 Python SDK（cos-python-sdk-v5 的 `CosS3Auth`）逐字节对齐。
/// 定值是拿 SDK 本身、用合成密钥与钉死时间离线跑出来的，不是我自己照文档重算的。
#[test]
fn cos_signature_matches_the_official_sdk() {
    let canonical = "content-type=image%2Fpng&host=markd-1253518225.cos.ap-nanjing.myqcloud.com";
    let cases = [
        (
            "markd/probe/shot a#1.png",
            "put\n/markd/probe/shot a#1.png\n\ncontent-type=image%2Fpng&host=markd-1253518225.cos.ap-nanjing.myqcloud.com\n",
            "sha1\n1763699940;1763710000\naf71ddaf8e5d91ca3b824bf75c58e15c6b69337d\n",
            "q-sign-algorithm=sha1&q-ak=AKIDSYNTHETICCOSKEY00000000000000&q-sign-time=1763699940;1763710000&q-key-time=1763699940;1763710000&q-header-list=content-type;host&q-url-param-list=&q-signature=99dffa25cc8749ea4d8a3b5f663bb82a2c27ddcf",
        ),
        (
            "markd/probe/测试 图#2.png",
            "put\n/markd/probe/测试 图#2.png\n\ncontent-type=image%2Fpng&host=markd-1253518225.cos.ap-nanjing.myqcloud.com\n",
            "sha1\n1763699940;1763710000\n4f736e89289c2778156f34014dc0ba0b069abdb3\n",
            "q-sign-algorithm=sha1&q-ak=AKIDSYNTHETICCOSKEY00000000000000&q-sign-time=1763699940;1763710000&q-key-time=1763699940;1763710000&q-header-list=content-type;host&q-url-param-list=&q-signature=8123561f1104064424515dbd2f57004131704015",
        ),
        (
            "markd/2026-11-21/09_a1b2c3_Shot.png",
            "put\n/markd/2026-11-21/09_a1b2c3_Shot.png\n\ncontent-type=image%2Fpng&host=markd-1253518225.cos.ap-nanjing.myqcloud.com\n",
            "sha1\n1763699940;1763710000\nc7724c81059908a025a90fd6f0d671a2c3e89e4f\n",
            "q-sign-algorithm=sha1&q-ak=AKIDSYNTHETICCOSKEY00000000000000&q-sign-time=1763699940;1763710000&q-key-time=1763699940;1763710000&q-header-list=content-type;host&q-url-param-list=&q-signature=7e64a0ef557cafd4a0e87ba6ab0c45001f62f182",
        ),
    ];
    let (hdr, list) = cos_signed_headers(COS_HOST, "image/png");
    assert_eq!(hdr, canonical, "头串与官方不一致");
    assert_eq!(list, "content-type;host", "q-header-list 与头串必须同源");
    let mut sigs = Vec::new();
    let mut encoding_matters = 0;
    for (key, want_fmt, want_sts, want_auth) in cases {
        let fmt = cos_format_str(key, &hdr);
        assert_eq!(fmt, want_fmt, "格式串（对象名要原样）");
        let sts = cos_string_to_sign(COS_SIGN_TIME, &fmt);
        assert_eq!(sts, want_sts, "待签字符串");
        let sig = cos_signature(COS_SK, COS_SIGN_TIME, &sts);
        assert_eq!(
            cos_authorization(COS_SID, COS_SIGN_TIME, &list, &sig),
            want_auth,
            "Authorization"
        );
        sigs.push(sig);
        // 反例：对象名先百分号编码再进签名。实测这样腾讯云回 SignatureDoesNotMatch，
        // 所以带空格 / `#` / 中文的键必须与定值不同——否则这个测试是空转的。
        // 纯 ASCII 那条（第三个用例）编码前后一字不差，本来就没有差异可比，
        // 它的作用是覆盖真实保存路径的形状。
        let encoded = uri_encode(key, false);
        if encoded != key {
            encoding_matters += 1;
            assert_ne!(
                cos_string_to_sign(COS_SIGN_TIME, &cos_format_str(&encoded, &hdr)),
                want_sts,
                "对象名编码后应与原样不同：{key}"
            );
        }
    }
    // 三个用例里恰好两个含需要编码的字符：少了就说明这批定值退化成比同一份数据。
    assert_eq!(encoding_matters, 2, "覆盖编码差异的用例数不对");
    // 三个对象名互不相同 ⇒ 三个签名互不相同（防整段断言退化成比同一份数据）。
    assert_eq!(
        sigs.iter().collect::<std::collections::HashSet<_>>().len(),
        3
    );
    assert_ne!(
        cos_signature(
            "another-secret-key-0000000000000",
            COS_SIGN_TIME,
            &cos_string_to_sign(COS_SIGN_TIME, "put\n/a.png\n\nx\n")
        ),
        cos_signature(
            COS_SK,
            COS_SIGN_TIME,
            &cos_string_to_sign(COS_SIGN_TIME, "put\n/a.png\n\nx\n")
        ),
        "换一把 SecretKey 就是另一个签名"
    );
}

/// 两段式密钥：SignKey 是 `hex(HMAC-SHA1(SecretKey, q-sign-time))` 这段十六进制本身。
#[test]
fn cos_sign_time_and_two_stage_key() {
    assert_eq!(cos_sign_time(1763700000), COS_SIGN_TIME);
    let sign_key = hmac_sha1_hex(COS_SK.as_bytes(), COS_SIGN_TIME);
    assert_eq!(sign_key.len(), 40, "SHA1 摘要转十六进制是 40 个字符");
    assert!(sign_key.chars().all(|c| c.is_ascii_hexdigit()));
    // SignKey 直接当密钥用（不是再哈希一次），所以这一步错则整链错。
    assert_eq!(
        hmac_sha1_hex(sign_key.as_bytes(), "sha1\nx\n"),
        cos_signature(COS_SK, COS_SIGN_TIME, "sha1\nx\n")
    );
}

/// 地域归一：编码、控制台全称、城市简称、endpoint 与桶域名都收；认不出的不猜。
#[test]
fn cos_region_normalization_covers_spellings_without_guessing() {
    for input in [
        "ap-nanjing",
        "  AP-Nanjing ",
        "南京",
        "公有云园区-中国-南京",
        "中国-南京",
    ] {
        assert_eq!(normalize_cos_region(input), "ap-nanjing", "{input}");
    }
    for input in [
        "cos.ap-nanjing.myqcloud.com",
        "https://cos.ap-nanjing.myqcloud.com",
        "markd-1253518225.cos.ap-nanjing.myqcloud.com",
        "markd-1253518225.cos.ap-nanjing.myqcloud.com/",
    ] {
        assert_eq!(normalize_cos_region(input), "ap-nanjing", "{input}");
    }
    // 名字里带「一」「金融」「（美西）」的必须走长的那条，别被短城市名抢走。
    assert_eq!(normalize_cos_region("北京一区（已售罄）"), "ap-beijing-1");
    // 不带括号说明的写法只能靠城市表兜住，所以这条单独测：表里的全称匹配不上它。
    assert_eq!(normalize_cos_region("北京一区"), "ap-beijing-1");
    assert_eq!(normalize_cos_region("上海金融"), "ap-shanghai-fsi");
    assert_eq!(normalize_cos_region("深圳金融"), "ap-shenzhen-fsi");
    assert_eq!(normalize_cos_region("硅谷"), "na-siliconvalley");
    assert_eq!(normalize_cos_region("硅谷（美西）"), "na-siliconvalley");
    assert_eq!(normalize_cos_region("弗吉尼亚"), "na-ashburn");
    assert_eq!(normalize_cos_region("中国香港"), "ap-hongkong");
    assert_eq!(normalize_cos_region("上海"), "ap-shanghai");
    assert_eq!(normalize_cos_region("北京"), "ap-beijing");
    assert_eq!(normalize_cos_region(""), "");
    // 认不出的原样返回，由 check_cos_region 报错，不在这里瞎猜。
    assert_eq!(normalize_cos_region("火星"), "火星");
    assert_eq!(normalize_cos_region("腾讯云"), "腾讯云");
}

/// 校验：表里的与形如 `ap-xxx` 的新地域放行；中文乱写报错并列出全表；加速域名单独提示。
#[test]
fn cos_check_region_passes_shaped_ids_and_lists_named_ones() {
    assert!(check_cos_region("ap-nanjing").is_ok());
    assert!(check_cos_region("me-saudi-arabia").is_ok());
    // 腾讯云还在开新区：没在表里但形状对的放行。
    assert!(check_cos_region("ap-nowhere-9").is_ok());
    let err = check_cos_region("火星").unwrap_err();
    assert!(err.contains("ap-nanjing"), "{err}");
    assert!(err.contains("南京（ap-nanjing）"), "要带中文对照：{err}");
    assert!(
        err.contains("法兰克福（eu-frankfurt）"),
        "全表都要列出来：{err}"
    );
    assert!(check_cos_region("").is_err());
    let acc = check_cos_region("accelerate").unwrap_err();
    assert!(acc.contains("全球加速"), "{acc}");
    // 中文没被归一时不能因为「含字母」就放行。
    assert!(check_cos_region("ap-南京").is_err());
}

/// 主机名、公网地址与签名头同源；自定义前缀优先。
#[test]
fn cos_host_and_public_url_follow_bucket_and_region() {
    let c = cos_cfg();
    assert_eq!(cos_host(&c), COS_HOST);
    assert_eq!(
        cos_public_url(&c, "markd/kat/a.png"),
        "https://markd-1253518225.cos.ap-nanjing.myqcloud.com/markd/kat/a.png"
    );
    let mut cdn = cos_cfg();
    cdn.public_base = "cdn.example.com/".into();
    assert_eq!(
        cos_public_url(&cdn, "a.png"),
        "https://cdn.example.com/a.png"
    );
    // 断言走 cos_format_str（真正签名的那条）：对象名原样、头值编码。
    let key = "markd/kat/测试 图#1.png";
    let (hdr, list) = cos_signed_headers(COS_HOST, "image/png");
    assert_eq!(cos_format_str(key, &hdr), format!("put\n/{key}\n\n{hdr}\n"));
    assert_eq!(list, "content-type;host");
    assert!(hdr.contains("image%2Fpng"), "头值里的 / 要编码：{hdr}");
    assert!(!hdr.contains("测试"), "签名头里没有中文，对象名才有得对照");
    // 桶名多粘斜杠时，主机名与格式串都得剥掉，只剥一边就签不上。
    let mut sloppy = cos_cfg();
    sloppy.cos_bucket = " /markd-1253518225/ ".into();
    assert_eq!(cos_host(&sloppy), COS_HOST);
}

/// 错误正文是 XML（下面几条 Code/Message 都是实测抓回来的原样）。
#[test]
fn cos_error_translates_the_measured_codes() {
    let sig = "<Error><Code>SignatureDoesNotMatch</Code><Message>The Signature you specified is invalid.</Message></Error>";
    let msg = cos_error(403, sig);
    assert!(msg.contains("HTTP 403"), "{msg}");
    assert!(msg.contains("SecretKey 不对"), "{msg}");
    assert!(
        msg.contains("The Signature you specified is invalid"),
        "腾讯云原话要带出来：{msg}"
    );
    let ak = "<Error><Code>InvalidAccessKeyId</Code><Message>The Access Key Id you provided does not exist in our records</Message></Error>";
    assert!(cos_error(403, ak).contains("SecretId"), "{ak}");
    let exp = "<Error><Code>AccessDenied</Code><Message>Request has expired</Message></Error>";
    let m = cos_error(403, exp);
    assert!(m.contains("签名已过期"), "{m}");
    assert!(m.contains("Request has expired"), "{m}");
    let deny = "<Error><Code>AccessDenied</Code><Message>Access Denied.</Message></Error>";
    assert!(cos_error(403, deny).contains("写权限"), "{deny}");
    let nb = "<Error><Code>NoSuchBucket</Code><Message>The specified bucket does not exist.</Message></Error>";
    assert!(cos_error(404, nb).contains("桶不存在"), "{nb}");
    // 实测原文里带 XML 实体，展示前要还原成 <bucketname>-<appid>。
    let irp = "<Error><Code>InvalidRequest</Code><Message>Missing required header for this request: Appid, Bucket format should be &lt;bucketname&gt;-&lt;appid&gt;</Message></Error>";
    let m2 = cos_error(400, irp);
    assert!(m2.contains("名称-APPID"), "{m2}");
    assert!(m2.contains("<bucketname>-<appid>"), "实体要还原：{m2}");
    assert!(!m2.contains("&lt;"), "不该把转义符丢给用户：{m2}");
    assert!(cos_error(503, "<Error><Code>SlowDown</Code></Error>").contains("稍后重试"));
    let odd = cos_error(
        500,
        "<Error><Code>InternalError</Code><Message>boom</Message></Error>",
    );
    assert!(odd.contains("InternalError"), "{odd}");
    let html = cos_error(502, &format!("<html>{}</html>", "x".repeat(500)));
    assert!(html.contains("<html>"), "{html}");
    assert!(
        html.chars().count() < 400,
        "正文没截断：{}",
        html.chars().count()
    );
    // 二次转义 &amp;lt; 只能还原一层。
    assert_eq!(xml_unescape("&amp;lt;"), "&lt;");
}

/// 缺项提示要点名到底缺哪一项。
#[test]
fn cos_validate_names_the_missing_field() {
    let c = cos_cfg();
    c.validate().expect("配齐了就该通过");
    let mut no_bucket = cos_cfg();
    no_bucket.cos_bucket = String::new();
    assert!(no_bucket.validate().unwrap_err().contains("存储桶名"));
    let mut bad_region = cos_cfg();
    bad_region.cos_region = "火星".into();
    assert!(bad_region.validate().unwrap_err().contains("ap-nanjing"));
    let mut no_key = cos_cfg();
    no_key.cos_secret_key = String::new();
    assert!(no_key.validate().unwrap_err().contains("SecretId"));
    let mut no_id = cos_cfg();
    no_id.cos_secret_id = String::new();
    assert!(no_id.validate().unwrap_err().contains("SecretKey"));
}

/// 新平台是独立一档：下拉九个选项、配置里的平台取值是 `tencent`。
#[test]
fn cos_kind_is_a_platform_of_its_own() {
    assert_eq!(ImageHostKind::ALL.len(), 9);
    assert!(ImageHostKind::ALL.contains(&ImageHostKind::Tencent));
    assert_eq!(ImageHostKind::Tencent.label(), "腾讯云 COS");
    assert_eq!(ImageHostKind::Tencent.platform_name(), "腾讯云");
    assert!(ImageHostKind::Tencent.is_enabled());
    assert_eq!(
        serde_json::to_string(&ImageHostKind::Tencent).unwrap(),
        "\"tencent\""
    );
    // 从 Config 过来时地域已经归一，且不需要令牌那三项（仓库平台用的）。
    let mut cfg0 = crate::workspace::Config::default();
    cfg0.image_host = ImageHostKind::Tencent;
    cfg0.image_host_cos_region = "公有云园区-中国-南京".into();
    cfg0.image_host_cos_bucket = "markd-1253518225".into();
    cfg0.image_host_cos_secret_id = "AKIDX".into();
    cfg0.image_host_cos_secret_key = "SKX".into();
    let h = ImageHostConfig::from_config(&cfg0);
    assert_eq!(h.cos_region, "ap-nanjing");
    assert_eq!(cos_host(&h), "markd-1253518225.cos.ap-nanjing.myqcloud.com");
    h.validate().unwrap();
}

/// 保存路径模板、公网地址与格式串三处接得上。
#[test]
fn cos_path_and_url_follow_the_template() {
    let mut c = cos_cfg();
    c.path_pattern = "markd/{year}/{month}/{day}/{hour}_{random}_{filename}{.suffix}".into();
    let t = fixed_time();
    let name = remote_name_for(&c, "截图 Shot.PNG");
    assert_eq!(name, "Shot.png");
    let path = object_path(&c, &name, &t);
    // 期望值用 join 拼出来：写成字面量时这串日期样式的文本会被显示层改写。
    let want = ["markd", "2026", "11", "17", "09_a1b2c3_Shot.png"].join("/");
    assert_eq!(path, want);
    assert_eq!(
        cos_public_url(&c, &path),
        format!("https://{COS_HOST}/{want}")
    );
    let (hdr, _) = cos_signed_headers(COS_HOST, "image/png");
    // 格式串里的对象名是原样的路径。
    assert_eq!(
        cos_format_str(&path, &hdr),
        format!("put\n/{want}\n\n{hdr}\n")
    );
}

#[test]
fn retryable_errors_cover_rate_limit_5xx_and_network_only() {
    for e in [
        "Gitee 返回 HTTP 429（请检查令牌权限、用户名和仓库名）",
        "GitHub 上传失败（HTTP 502）：网关错误",
        "七牛上传失败（HTTP 503）：服务不可用",
        "网络请求失败：timed out",
        "网络请求失败：connection reset by peer",
    ] {
        assert!(is_retryable_upload_error(e), "应重试：{e}");
    }
    for e in [
        "Gitee 上传失败（HTTP 401）：Unauthorized",
        "GitHub 上传失败（HTTP 403）：无权限",
        "七牛上传失败（HTTP 400）：Bad Request",
        "图床未开启",
        "图片太大（20 MB），图床上限 10 MB",
    ] {
        assert!(!is_retryable_upload_error(e), "不该重试：{e}");
    }
}

#[test]
fn upload_retry_recovers_from_transient_failures_with_exponential_backoff() {
    let mut calls = 0;
    let mut delays = Vec::new();
    let result = with_upload_retry(
        || {
            calls += 1;
            match calls {
                1 => Err("Gitee 返回 HTTP 429（请检查令牌权限、用户名和仓库名）".to_string()),
                2 => Err("网络请求失败：timed out".to_string()),
                _ => Ok("https://cdn.example.com/a.webp"),
            }
        },
        3,
        400,
        |ms| delays.push(ms),
    );
    assert_eq!(result.unwrap(), "https://cdn.example.com/a.webp");
    assert_eq!(calls, 3);
    assert_eq!(delays, vec![400, 800], "应按 400ms、800ms 指数退避");
}

#[test]
fn upload_retry_stops_immediately_on_non_retryable_error() {
    let mut calls = 0;
    let result: Result<(), String> = with_upload_retry(
        || {
            calls += 1;
            Err("GitHub 上传失败（HTTP 403）：无权限".to_string())
        },
        3,
        400,
        |_| panic!("配置错误不该退避等待"),
    );
    assert!(result.is_err());
    assert_eq!(calls, 1);
}

#[test]
fn upload_retry_gives_up_after_max_attempts() {
    let mut calls = 0;
    let mut delays = Vec::new();
    let result: Result<(), String> = with_upload_retry(
        || {
            calls += 1;
            Err("OSS 上传失败（HTTP 500）：内部错误".to_string())
        },
        3,
        400,
        |ms| delays.push(ms),
    );
    assert!(result.unwrap_err().contains("HTTP 500"));
    assert_eq!(calls, 3);
    assert_eq!(delays, vec![400, 800]);
}

/// 起一个只应答一次请求的本地 HTTP 服务，返回可访问 URL。
fn one_shot_http_server(status: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定本地端口失败");
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = "ok";
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/image.png")
}

#[test]
fn link_check_accepts_2xx_and_flags_404() {
    let ok = one_shot_http_server("200 OK");
    assert_eq!(check_remote_image_link(&ok), ImageLinkCheck::Ok(200));

    let missing = one_shot_http_server("404 Not Found");
    let got = check_remote_image_link(&missing);
    assert!(got.is_broken(), "{got:?}");
    assert_eq!(got.label(), "HTTP 404");
}

#[test]
fn network_probe_reports_online_when_a_target_accepts_tcp() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    assert!(
        probe_network_addresses(&[addr], std::time::Duration::from_millis(300)),
        "本地监听端口可连接，应判定为有网"
    );
    drop(listener);
    assert!(
        !probe_network_addresses(&[addr], std::time::Duration::from_millis(300)),
        "端口关闭后连接失败，应判定为无网"
    );
}

#[test]
fn upload_retry_online_fails_fast_when_offline_and_gives_actionable_hint() {
    let mut calls = 0;
    let result: Result<(), String> = with_upload_retry_online(
        || {
            calls += 1;
            Ok(())
        },
        5,
        800,
        5_000,
        |_| panic!("断网不该退避等待"),
        || false,
    );
    let err = result.unwrap_err();
    assert_eq!(calls, 0, "断网时不应发起上传请求");
    assert!(is_offline_upload_error(&err), "{err}");
    assert!(err.contains("当前无网络连接"), "{err}");
    assert!(err.contains("已保留本地图片"), "{err}");
    assert!(err.contains("请检查网络"), "{err}");
}

#[test]
fn upload_retry_online_recovers_after_transient_network_and_5xx() {
    let mut calls = 0;
    let mut delays = Vec::new();
    let result = with_upload_retry_online(
        || {
            calls += 1;
            match calls {
                1 => Err("网络请求失败：connection reset by peer".to_string()),
                2 => Err("OSS 上传失败（HTTP 503）：服务暂不可用".to_string()),
                _ => Ok("https://cdn.example.com/a.png"),
            }
        },
        5,
        800,
        5_000,
        |ms| delays.push(ms),
        || true,
    );
    assert_eq!(result.unwrap(), "https://cdn.example.com/a.png");
    assert_eq!(calls, 3);
    assert_eq!(delays, vec![800, 1600], "应按 800ms、1600ms 指数退避");
}

#[test]
fn upload_retry_online_stops_early_when_network_drops_mid_retry() {
    let mut calls = 0;
    let mut probes = 0;
    let result: Result<(), String> = with_upload_retry_online(
        || {
            calls += 1;
            Err("网络请求失败：dns error".to_string())
        },
        5,
        800,
        5_000,
        |_| panic!("已断网不该继续退避"),
        || {
            probes += 1;
            probes == 1
        },
    );
    let err = result.unwrap_err();
    assert_eq!(calls, 1, "首次请求失败并探测到断网后应停止重试");
    assert!(is_offline_upload_error(&err), "{err}");
}

#[test]
fn upload_retry_online_exhausts_attempts_with_backoff_cap() {
    let mut calls = 0;
    let mut delays = Vec::new();
    let result: Result<(), String> = with_upload_retry_online(
        || {
            calls += 1;
            Err("七牛上传失败（HTTP 500）：内部错误".to_string())
        },
        5,
        800,
        5_000,
        |ms| delays.push(ms),
        || true,
    );
    let err = result.unwrap_err();
    assert_eq!(calls, 5);
    assert_eq!(
        delays,
        vec![800, 1600, 3200, 5000],
        "退避应指数增长并封顶 5 秒"
    );
    assert!(err.contains("已自动重试 5 次"), "{err}");
    assert!(err.contains("HTTP 500"), "{err}");
}

#[test]
fn upload_retry_online_does_not_retry_permanent_config_errors() {
    let mut calls = 0;
    let result: Result<(), String> = with_upload_retry_online(
        || {
            calls += 1;
            Err("GitHub 上传失败（HTTP 403）：无权限".to_string())
        },
        5,
        800,
        5_000,
        |_| panic!("配置错误不该退避"),
        || true,
    );
    assert!(result.unwrap_err().contains("HTTP 403"));
    assert_eq!(calls, 1);
}
