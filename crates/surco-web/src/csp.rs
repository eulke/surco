//! Canonical Content-Security-Policy definitions and pure-Rust SHA-256 + base64
//! encoder for strict inline script hashes (`'sha256-...'`).
//!
//! Per W3C CSP3 §8.1, `frame-ancestors` is valid only in HTTP response headers
//! and must not appear in `<meta http-equiv="Content-Security-Policy">`.

macro_rules! web_app_csp_meta_lit {
    () => {
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'"
    };
}

/// Strict CSP policy for interactive WebAssembly bundles embedded in `<meta>`.
///
/// Omits `frame-ancestors` per W3C CSP3 §8.1 while keeping `style-src 'self'`
/// (no `<style>` tag injection) and `style-src-attr 'unsafe-inline'` for
/// CSSOM/layout style properties.
pub const WEB_APP_CSP_META: &str = web_app_csp_meta_lit!();

/// Strict CSP policy for HTTP `Content-Security-Policy` headers serving
/// interactive WebAssembly bundles.
pub const WEB_APP_CSP_HEADER: &str = concat!(web_app_csp_meta_lit!(), "; frame-ancestors 'none'");

/// Builds the `<meta>` CSP policy for static exported HTML pages.
///
/// Permits both linked same-origin stylesheets (`'self'`) and embedded
/// `<style>` blocks (`'unsafe-inline'`), and authorizes only the hashed copy
/// script when `script_hash` is provided. Omits `frame-ancestors` per CSP3 §8.1.
#[must_use]
pub fn static_page_csp_meta(script_hash: Option<&str>) -> String {
    match script_hash.map(str::trim).filter(|s| !s.is_empty()) {
        Some(hash) => format!(
            "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src {hash}; img-src 'self'; font-src 'self'; base-uri 'none'"
        ),
        None => "default-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self'; font-src 'self'; base-uri 'none'".to_string(),
    }
}

const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Returns the `'sha256-...'` CSP source token for an inline script's exact text.
#[must_use]
pub fn script_hash(script: &str) -> String {
    let digest = sha256(script.as_bytes());
    format!("'sha256-{}'", base64_encode(&digest))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let b = &chunk[i * 4..i * 4 + 4];
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_abc_vector() {
        // SHA-256("abc") = ba7816bf 8f01cfea 414140de 5dae2223 b00361a3 96177a9c b410ff61 f20015ad
        // Base64 = ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=
        assert_eq!(
            script_hash("abc"),
            "'sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0='"
        );
    }

    #[test]
    fn csp_policies_follow_csp3_meta_and_header_rules() {
        assert!(!WEB_APP_CSP_META.contains("frame-ancestors"));
        assert!(WEB_APP_CSP_META.contains("style-src 'self'"));
        assert!(WEB_APP_CSP_META.contains("style-src-attr 'unsafe-inline'"));
        assert!(WEB_APP_CSP_META.contains("base-uri 'none'"));

        assert!(WEB_APP_CSP_HEADER.starts_with(WEB_APP_CSP_META));
        assert!(WEB_APP_CSP_HEADER.contains("frame-ancestors 'none'"));

        let hashed = static_page_csp_meta(Some("'sha256-abc='"));
        assert!(!hashed.contains("frame-ancestors"));
        assert!(hashed.contains("style-src 'self' 'unsafe-inline'"));
        assert!(hashed.contains("script-src 'sha256-abc='"));
        assert!(hashed.contains("base-uri 'none'"));

        let no_script = static_page_csp_meta(None);
        assert!(!no_script.contains("frame-ancestors"));
        assert!(!no_script.contains("script-src"));
        assert!(no_script.contains("style-src 'self' 'unsafe-inline'"));
    }
}
