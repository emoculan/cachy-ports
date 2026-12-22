//! Curated TCP port table and UDP service labels, backed by `crate::apps`.

pub const DISCOVERY_PORTS: &[u16] = &[443, 80, 22, 445, 53];

pub const ALL_PORTS: &[u16] = &[
    21, 22, 23, 25, 53, 80, 88, 110, 111, 139, 143, 389, 443, 445, 465, 515, 548, 554, 587, 631,
    636, 853, 873, 993, 995, 1883, 2049, 2323, 3000, 3306, 3389, 5000, 5357, 5432, 5900, 5901,
    6379, 7000, 8000, 8008, 8009, 8080, 8081, 8096, 8443, 8883, 8888, 9000, 9100, 9443, 27017,
    32400,
];

pub fn describe_tcp(port: u16) -> Option<(&'static str, &'static str)> {
    crate::apps::lookup_tcp(port).map(|e| (e.slug, e.class))
}

pub fn describe(port: u16) -> (&'static str, &'static str) {
    describe_tcp(port).unwrap_or(("tcp", "unknown"))
}

pub fn describe_socket(port: u16, proto: &str) -> (&'static str, &'static str) {
    crate::apps::describe_doctor_socket(port, proto)
}
