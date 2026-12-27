//! As much of HTTP/1.1 as one small server needs: reading a request, writing an answer.

const LONGEST_HEAD: usize = 16 << 10;

/// The first part of a request: everything before the body.
#[derive(Debug, PartialEq)]
pub(crate) struct Head {
    pub method: String,
    pub path: String,
    /// Names in small letters.
    headers: Vec<(String, String)>,
}

impl Head {
    /// The value of a header that is there once. Twice with different values counts as not there.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut found = self.headers.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str());
        let first = found.next()?;
        found.all(|v| v == first).then_some(first)
    }

    pub fn has(&self, name: &str) -> bool {
        self.headers.iter().any(|(n, _)| n == name)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Part<T> {
    /// More bytes are needed.
    Wait,
    /// The status to refuse with.
    Bad(u16),
    Done(T),
}

/// The head and where the body begins.
pub(crate) fn head(bytes: &[u8]) -> Part<(Head, usize)> {
    let Some(end) = find(bytes, b"\r\n\r\n").filter(|end| *end <= LONGEST_HEAD) else {
        return if bytes.len() > LONGEST_HEAD { Part::Bad(431) } else { Part::Wait };
    };
    let Ok(text) = std::str::from_utf8(&bytes[..end]) else { return Part::Bad(400) };
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) = (first.next(), first.next(), first.next(), first.next())
    else {
        return Part::Bad(400);
    };
    if !version.starts_with("HTTP/1.") {
        return Part::Bad(505);
    }
    let mut headers = Vec::new();
    for line in lines {
        match line.split_once(':') {
            Some((name, value)) if !name.is_empty() && !name.contains(char::is_whitespace) => {
                headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
            }
            _ => return Part::Bad(400),
        }
    }
    let path = target.split('?').next().unwrap_or("").to_string();
    Part::Done((Head { method: method.to_string(), path, headers }, end + 4))
}

/// The body, from the bytes behind the head.
pub(crate) fn body(head: &Head, bytes: &[u8], longest: usize) -> Part<Vec<u8>> {
    if head.has("transfer-encoding") {
        // Both at once is a known way to smuggle one request inside another.
        if head.has("content-length") {
            return Part::Bad(400);
        }
        return match head.header("transfer-encoding") {
            Some(v) if v.eq_ignore_ascii_case("chunked") => chunks(bytes, longest),
            _ => Part::Bad(501),
        };
    }
    if !head.has("content-length") {
        return Part::Bad(411);
    }
    let digits = head.header("content-length").filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    match digits.map(str::parse::<usize>) {
        None => Part::Bad(400),
        Some(Ok(length)) if length <= longest => match bytes.get(..length) {
            Some(body) => Part::Done(body.to_vec()),
            None => Part::Wait,
        },
        Some(_) => Part::Bad(413),
    }
}

fn chunks(mut bytes: &[u8], longest: usize) -> Part<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(end) = find(bytes, b"\r\n") else {
            return if bytes.len() > 1024 { Part::Bad(400) } else { Part::Wait };
        };
        let size = std::str::from_utf8(&bytes[..end]).unwrap_or("").split(';').next().unwrap_or("").trim();
        if size.is_empty() || !size.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Part::Bad(400);
        }
        let size = usize::from_str_radix(size, 16).unwrap_or(usize::MAX);
        if size > longest - out.len() {
            return Part::Bad(413);
        }
        bytes = &bytes[end + 2..];
        if size == 0 {
            // Headers may follow the last piece; they end with an empty line and mean nothing to us.
            let over = bytes.starts_with(b"\r\n") || find(bytes, b"\r\n\r\n").is_some();
            return match over {
                true => Part::Done(out),
                false if bytes.len() > LONGEST_HEAD => Part::Bad(431),
                false => Part::Wait,
            };
        }
        let Some(piece) = bytes.get(..size + 2) else { return Part::Wait };
        if &piece[size..] != b"\r\n" {
            return Part::Bad(400);
        }
        out.extend_from_slice(&piece[..size]);
        bytes = &bytes[size + 2..];
    }
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

pub(crate) fn answer(status: u16, body: &str) -> Vec<u8> {
    let word = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    };
    let extra = match status {
        401 => "WWW-Authenticate: Bearer\r\n",
        405 => "Allow: POST\r\n",
        _ => "",
    };
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    let length = body.len();
    format!("HTTP/1.1 {status} {word}\r\n{extra}{kind}Content-Length: {length}\r\nConnection: close\r\n\r\n{body}")
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> (Head, usize) {
        match head(text.as_bytes()) {
            Part::Done(done) => done,
            other => panic!("{other:?}"),
        }
    }

    fn chunked(bytes: &str, longest: usize) -> Part<Vec<u8>> {
        body(&parsed("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").0, bytes.as_bytes(), longest)
    }

    #[test]
    fn a_head_is_read_with_its_names_in_small_letters() {
        let text = "POST /mcp?x=1 HTTP/1.1\r\nHost:  a:1 \r\nX-Thing: b\r\n\r\nrest";
        let (head, at) = parsed(text);
        assert_eq!((head.method.as_str(), head.path.as_str(), &text[at..]), ("POST", "/mcp", "rest"));
        assert_eq!(head.header("host"), Some("a:1"));
        assert_eq!(head.header("x-thing"), Some("b"));
    }

    #[test]
    fn a_broken_or_endless_head_is_refused() {
        assert_eq!(head(b"POST /mcp HTTP/1.1\r\nHost: a\r\n"), Part::Wait);
        assert_eq!(head(b"what\r\n\r\n"), Part::Bad(400));
        assert_eq!(head(b"GET / HTTP/1.1\r\nno colon\r\n\r\n"), Part::Bad(400));
        assert_eq!(head(b"GET / HTTP/2\r\n\r\n"), Part::Bad(505));
        assert_eq!(head(&[b'x'; 20_000]), Part::Bad(431));
    }

    #[test]
    fn a_body_comes_by_length_or_in_pieces() {
        let (head, _) = parsed("POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\n");
        assert_eq!(body(&head, b"hell", 10), Part::Wait);
        assert_eq!(body(&head, b"hello more", 10), Part::Done(b"hello".to_vec()));
        assert_eq!(body(&head, b"hello", 4), Part::Bad(413));
        assert_eq!(chunked("3\r\nhel\r\n2;x=y\r\nlo\r\n0\r\n\r\n", 10), Part::Done(b"hello".to_vec()));
        assert_eq!(chunked("3\r\nhel\r\n2\r\nlo\r\n0\r\n", 10), Part::Wait);
    }

    #[test]
    fn lengths_that_lie_are_refused() {
        for length in ["-1", "+5", "", "five", "5, 5"] {
            let (head, _) = parsed(&format!("POST / HTTP/1.1\r\nContent-Length: {length}\r\n\r\n"));
            assert_eq!(body(&head, b"hello", 10), Part::Bad(400), "{length}");
        }
        let (head, _) = parsed("POST / HTTP/1.1\r\nContent-Length: 99999999999999999999999\r\n\r\n");
        assert_eq!(body(&head, b"hello", 10), Part::Bad(413));
        let (head, _) = parsed("POST / HTTP/1.1\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n");
        assert_eq!(body(&head, b"0\r\n\r\n", 10), Part::Bad(400));
        assert_eq!(chunked("ffffffffffffffffffffff\r\n", 10), Part::Bad(413));
        assert_eq!(chunked("ffffffffffffffff\r\n", 10), Part::Bad(413));
        assert_eq!(chunked("zz\r\n", 10), Part::Bad(400));
        assert_eq!(chunked("6\r\nsecret\r\n6\r\nsecret\r\n0\r\n\r\n", 10), Part::Bad(413));
    }
}
