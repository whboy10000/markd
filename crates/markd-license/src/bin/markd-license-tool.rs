//! `markd-license-tool`：许可密钥 / 发布包签名 / 测试凭证签发工具。
//!
//! 用法：
//! - `markd-license-tool keygen [kid]`：生成新的 Ed25519 许可密钥对（私钥只打印到标准输出，注意保存）；
//! - `markd-license-tool pubkey <seed>`：由私钥种子推导公钥（base64）；
//! - `markd-license-tool sign-token <seed> <kid> <install_id> [days]`：签发测试用安装许可凭证；
//! - `markd-license-tool sign <seed> <file>`：为发布包生成 `file.sig`（base64 分离签名）并打印 sha256；
//! - `markd-license-tool verify <pubkey_b64> <file> <sig_file>`：校验发布包签名（校验成功退出码 0）。

use std::process::ExitCode;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use markd_license::sign::{
    generate_seed, parse_seed, public_key_from_seed, public_key_to_base64, seed_to_base64,
    seed_to_hex, sign_message,
};
use markd_license::token::{INSTALL_LICENSE_TYP, InstallLicenseClaims};
use sha2::{Digest, Sha256};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("{}", usage());
        return ExitCode::from(2);
    };
    let rest = &args[1..];
    match cmd {
        "keygen" => {
            let kid = rest.first().map(String::as_str).unwrap_or("k1");
            let seed = match generate_seed() {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            let pubkey = match public_key_from_seed(&seed) {
                Ok(p) => p,
                Err(e) => return fail(e.to_string()),
            };
            println!("# kid（写入服务端 LICENSE_KID，同时用于客户端公钥标识）");
            println!("{kid}");
            println!("# 私钥 seed（写入服务端 LICENSE_PRIVATE_KEY，或存文件后用 LICENSE_PRIVATE_KEY_FILE 指向）");
            println!("{}", seed_to_base64(&seed));
            println!("# 私钥 seed（hex 形式，二选一）");
            println!("{}", seed_to_hex(&seed));
            println!("# 公钥（客户端构建时写入 MARKD_LICENSE_PUBLIC_KEYS）");
            println!("{kid}:{}", public_key_to_base64(&pubkey));
            eprintln!("注意：私钥只应存在于服务端，切勿提交到仓库或下发给客户端。");
            ExitCode::SUCCESS
        }
        "pubkey" => {
            let Some(raw) = rest.first() else {
                return fail("缺少 <seed>".into());
            };
            let seed = match parse_seed(raw) {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            match public_key_from_seed(&seed) {
                Ok(pk) => {
                    println!("{}", public_key_to_base64(&pk));
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e.to_string()),
            }
        }
        "sign-token" => {
            let (Some(seed_raw), Some(kid), Some(install_id)) =
                (rest.first(), rest.get(1), rest.get(2))
            else {
                return fail("用法：sign-token <seed> <kid> <install_id> [days]".into());
            };
            let seed = match parse_seed(seed_raw) {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            let days: i64 = rest.get(3).and_then(|d| d.parse().ok()).unwrap_or(7);
            let now = chrono::Utc::now();
            let claims = InstallLicenseClaims {
                iss: markd_license::token::LICENSE_ISSUER.to_string(),
                aud: markd_license::token::LICENSE_AUDIENCE.to_string(),
                sub: install_id.clone(),
                tier: "community".to_string(),
                org: None,
                features: Default::default(),
                iat: now.timestamp(),
                exp: (now + chrono::Duration::days(days)).timestamp(),
                jti: format!("dev-{}", now.timestamp()),
            };
            match sign_token(&seed, kid, &claims) {
                Ok(token) => {
                    println!("{token}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "sign" => {
            let (Some(seed_raw), Some(path)) = (rest.first(), rest.get(1)) else {
                return fail("用法：sign <seed> <file>".into());
            };
            let seed = match parse_seed(seed_raw) {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            let data = match std::fs::read(path) {
                Ok(d) => d,
                Err(e) => return fail(format!("读取 {path} 失败：{e}")),
            };
            let sig = match sign_message(&seed, &data) {
                Ok(s) => s,
                Err(e) => return fail(e.to_string()),
            };
            let sig_path = format!("{path}.sig");
            let encoded = format!("{}\n", STANDARD.encode(&sig));
            if let Err(e) = std::fs::write(&sig_path, encoded) {
                return fail(format!("写入 {sig_path} 失败：{e}"));
            }
            let digest = Sha256::digest(&data);
            println!("{}  {}", hex(&digest), path);
            eprintln!("已写出签名：{sig_path}");
            ExitCode::SUCCESS
        }
        "verify" => {
            let (Some(pubkey_b64), Some(path), Some(sig_path)) =
                (rest.first(), rest.get(1), rest.get(2))
            else {
                return fail("用法：verify <pubkey_b64> <file> <sig_file>".into());
            };
            let pubkey: [u8; 32] = match base64_decode_32(pubkey_b64) {
                Some(k) => k,
                None => return fail("公钥不是 32 字节 base64".into()),
            };
            let data = match std::fs::read(path) {
                Ok(d) => d,
                Err(e) => return fail(format!("读取 {path} 失败：{e}")),
            };
            let sig_text = match std::fs::read_to_string(sig_path) {
                Ok(t) => t,
                Err(e) => return fail(format!("读取 {sig_path} 失败：{e}")),
            };
            let sig = match STANDARD.decode(sig_text.trim()) {
                Ok(s) => s,
                Err(e) => return fail(format!("签名不是 base64：{e}")),
            };
            match ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pubkey.as_slice())
                .verify(&data, &sig)
            {
                Ok(()) => {
                    println!("签名有效：{path}");
                    ExitCode::SUCCESS
                }
                Err(_) => fail("签名无效".into()),
            }
        }
        _ => {
            eprintln!("{}", usage());
            ExitCode::from(2)
        }
    }
}

fn sign_token(
    seed: &[u8; 32],
    kid: &str,
    claims: &InstallLicenseClaims,
) -> Result<String, String> {
    let header = serde_json::json!({
        "alg": "EdDSA",
        "typ": INSTALL_LICENSE_TYP,
        "kid": kid,
    });
    let header_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).map_err(|e| e.to_string())?);
    let payload_b64 =
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).map_err(|e| e.to_string())?);
    let input = format!("{header_b64}.{payload_b64}");
    let sig = sign_message(seed, input.as_bytes()).map_err(|e| e.to_string())?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig)))
}

fn base64_decode_32(raw: &str) -> Option<[u8; 32]> {
    let bytes = STANDARD.decode(raw.trim()).ok()?;
    if bytes.len() != 32 {
        return None;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Some(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fail(msg: String) -> ExitCode {
    eprintln!("错误：{msg}");
    ExitCode::from(1)
}

fn usage() -> &'static str {
    "用法：markd-license-tool <keygen|pubkey|sign-token|sign|verify> ..."
}
