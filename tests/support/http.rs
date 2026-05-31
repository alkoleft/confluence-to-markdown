use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub struct MockHttpServer {
    address: SocketAddr,
    handle: JoinHandle<()>,
    requests: Arc<Mutex<Vec<String>>>,
}

pub struct MockHttpResponse {
    status_line: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl MockHttpResponse {
    pub fn new(status_line: &str, headers: &[(&str, &str)], body: &str) -> Self {
        Self {
            status_line: status_line.to_owned(),
            headers: headers
                .iter()
                .map(|(name, value)| (String::from(*name), String::from(*value)))
                .collect(),
            body: body.to_owned(),
        }
    }
}

impl MockHttpServer {
    pub fn respond_once(status_line: &str, headers: &[(&str, &str)], body: &str) -> Self {
        Self::respond_sequence(vec![MockHttpResponse::new(status_line, headers, body)])
    }

    pub fn respond_sequence(responses: Vec<MockHttpResponse>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind local mock server");
        let address = listener.local_addr().expect("read mock server address");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured_requests = Arc::clone(&requests);
        let handle = thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().expect("accept mock HTTP request");
                let request = read_http_request(&mut stream);
                captured_requests
                    .lock()
                    .expect("record mock HTTP request")
                    .push(String::from_utf8(request).expect("mock HTTP request must be UTF-8"));

                write!(stream, "{}\r\n", response.status_line).expect("write status line");
                for (name, value) in response.headers {
                    write!(stream, "{name}: {value}\r\n").expect("write header");
                }
                write!(
                    stream,
                    "content-length: {}\r\nconnection: close\r\n\r\n{}",
                    response.body.len(),
                    response.body
                )
                .expect("write body");
                stream.flush().expect("flush mock HTTP response");
                let _ = stream.shutdown(Shutdown::Write);
            }
        });

        Self {
            address,
            handle,
            requests,
        }
    }

    pub fn get(&self, path: &str) -> String {
        let mut stream = TcpStream::connect(self.address).expect("connect to mock HTTP server");
        let request = format!(
            "GET {path} HTTP/1.1\r\nhost: {}\r\nconnection: close\r\n\r\n",
            self.address
        );
        stream
            .write_all(request.as_bytes())
            .expect("write mock HTTP request");

        let mut response = Vec::new();
        loop {
            let mut chunk = [0_u8; 1024];
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(bytes_read) => response.extend_from_slice(&chunk[..bytes_read]),
                Err(error) if error.kind() == ErrorKind::ConnectionReset => break,
                Err(error) => panic!("read mock HTTP response: {error}"),
            }
        }
        String::from_utf8(response).expect("mock HTTP response must be UTF-8")
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .expect("read mock HTTP requests")
            .clone()
    }

    pub fn join(self) {
        self.handle.join().expect("mock HTTP server thread");
    }
}

fn read_http_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut request = Vec::new();
    loop {
        let mut chunk = [0_u8; 1024];
        let bytes_read = stream.read(&mut chunk).expect("read mock HTTP request");
        if bytes_read == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..bytes_read]);
        if request_is_complete(&request) {
            break;
        }
    }
    request
}

fn request_is_complete(request: &[u8]) -> bool {
    let Some(headers_end) = request.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&request[..headers_end]);
    let content_length = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    let body_start = headers_end + 4;
    content_length.is_none_or(|length| request.len() >= body_start + length)
}
