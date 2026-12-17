use crate::model::Description;

pub fn describe(
    name: Option<&str>,
    protocol: &str,
    port: u16,
    note: Option<&String>,
) -> Vec<Description> {
    let mut result = Vec::new();
    if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
        result.push(Description {
            text: note.clone(),
            source: "user".into(),
        });
    }
    let normalized = name.unwrap_or_default().to_lowercase();
    let normalized = normalized.strip_suffix(".exe").unwrap_or(&normalized);
    let text = match normalized {
        "node" | "nodejs" => Some("Node.js 프로세스"),
        "postgres" | "postgresql" => Some("PostgreSQL 데이터베이스"),
        "redis-server" | "redis" => Some("Redis 데이터 저장소"),
        "mysqld" | "mariadbd" => Some("MySQL / MariaDB 데이터베이스"),
        "nginx" => Some("Nginx 웹 서버 / 프록시"),
        "httpd" | "apache2" => Some("Apache HTTP 서버"),
        "mdnsresponder" => Some("Bonjour · 로컬 네트워크 이름 검색"),
        "sshd" => Some("SSH 원격 접속 서비스"),
        "ollama" => Some("Ollama 로컬 AI 서비스"),
        "com.docker.backend" | "docker-proxy" | "dockerd" => Some("Docker · 컨테이너 네트워크"),
        "java" | "javaw" => Some("Java 애플리케이션"),
        "python" | "python3" | "pythonw" => Some("Python 프로세스"),
        "code" | "code helper" => Some("Visual Studio Code 프로세스"),
        _ => None,
    };
    if let Some(text) = text {
        result.push(Description {
            text: text.into(),
            source: "process".into(),
        });
    }
    let convention = match (protocol, port) {
        ("tcp", 22) => Some("SSH"),
        ("tcp", 80) => Some("HTTP"),
        ("tcp", 443) => Some("HTTPS"),
        ("tcp" | "udp", 53) => Some("DNS"),
        ("udp", 5353) => Some("mDNS / Bonjour"),
        ("tcp", 3000 | 5173 | 8080 | 8000 | 4200) => Some("웹 개발 서버 / HTTP 서비스"),
        ("tcp", 3306) => Some("MySQL / MariaDB"),
        ("tcp", 5432) => Some("PostgreSQL"),
        ("tcp", 6379) => Some("Redis"),
        ("tcp", 27017) => Some("MongoDB"),
        ("tcp", 3389) => Some("원격 데스크톱"),
        ("tcp", 11434) => Some("Ollama API"),
        _ => None,
    };
    if let Some(service) = convention {
        result.push(Description {
            text: format!("{service}에 흔히 사용되는 포트 · 실제 서비스와 다를 수 있음"),
            source: "port-convention".into(),
        });
    }
    if result.is_empty() {
        result.push(Description {
            text: "설명 없음".into(),
            source: "unknown".into(),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn port_number_does_not_claim_a_framework() {
        let d = describe(Some("node.exe"), "tcp", 3000, None);
        assert_eq!(d[0].text, "Node.js 프로세스");
        assert_eq!(d[1].source, "port-convention");
        assert!(!d
            .iter()
            .any(|v| v.text.contains("Vite") || v.text.contains("Next.js")));
    }
    #[test]
    fn conventions_are_protocol_specific() {
        assert_eq!(describe(None, "udp", 5432, None)[0].source, "unknown");
        assert_eq!(
            describe(None, "tcp", 5432, None)[0].source,
            "port-convention"
        );
    }
}
