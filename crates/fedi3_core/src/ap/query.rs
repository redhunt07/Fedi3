/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Parameters in the address of a request.

/// The parameter as it was sent.
pub(super) fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// The parameter without percent-encoding.
pub(super) fn query_text(query: &str, name: &str) -> Option<String> {
    query_param(query, name).map(url_decode)
}

/// The address of the page of `collection` that starts at `cursor`.
///
/// A cursor holds the address of an actor or of a post. It is escaped because
/// clients normalise the link before they follow it (`|` becomes `%7C`), and an
/// address may hold `&`, `#` or `+`.
pub(super) fn page_link(collection: &str, cursor: &str) -> String {
    format!(
        "{collection}?page=true&cursor={}",
        urlencoding::encode(cursor)
    )
}

/// The parameter as a number, `None` when it is missing or not valid.
pub(super) fn query_number<T: std::str::FromStr>(query: &str, name: &str) -> Option<T> {
    query_param(query, name)?.parse().ok()
}

/// Decodes percent escapes, which carry UTF-8, and `+`.
pub(super) fn url_decode(s: &str) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let [byte, tail @ ..] = rest {
        rest = tail;
        match (byte, tail) {
            (b'+', _) => out.push(b' '),
            (b'%', [high, low, after @ ..]) => match (hex(*high), hex(*low)) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    rest = after;
                }
                _ => out.push(b'%'),
            },
            _ => out.push(*byte),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod query_tests {
    use super::*;

    #[test]
    fn parameters_are_found_by_their_whole_name() {
        let query = "xlimit=1&limit=20&limit=30&q=caff%C3%A8%26t=1&cursor=&flag";
        assert_eq!(query_number(query, "limit"), Some(20_u32));
        assert_eq!(query_text(query, "q").as_deref(), Some("caffè&t=1"));
        assert_eq!(query_param(query, "cursor"), Some(""));
        assert_eq!(query_number::<i64>(query, "cursor"), None);
        assert_eq!(query_param(query, "flag"), None);
        assert_eq!(query_param("", "limit"), None);
        assert_eq!(url_decode("%E2%9D%A4+%zz%4"), "❤ %zz%4");
    }
}
