//! The country a request came from (roadmap V1), on DB-IP's real file:
//! MORPHSCREEN_COUNTRY_DB (tools/country-db.sh fetches it). Without it these
//! tests say they were skipped and pass.

use morphscreen_api::country::Countries;

fn file() -> Option<String> {
    let f = std::env::var("MORPHSCREEN_COUNTRY_DB").ok();
    if f.is_none() {
        eprintln!("skipped: set MORPHSCREEN_COUNTRY_DB to run the country tests");
    }
    f
}

#[test]
fn an_address_gives_its_country_and_a_private_one_none() {
    let Some(f) = file() else { return };
    let c = Countries::open(&f).unwrap();
    let at = |ip: &str| c.country(ip.parse().unwrap());
    assert_eq!(at("8.8.8.8").as_deref(), Some("US"));
    assert_eq!(at("2405:200:1::1").as_deref(), Some("IN"), "IPv6 too");
    assert_eq!(at("49.36.0.1").as_deref(), Some("IN"));
    assert_eq!(at("10.0.0.1"), None);
    assert_eq!(at("127.0.0.1"), None);
}

#[test]
fn a_new_months_file_is_read_again_and_a_broken_one_leaves_the_last() {
    let Some(f) = file() else { return };
    let dir = std::env::temp_dir().join(format!("ms-country-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("country.mmdb");
    std::fs::copy(&f, &copy).unwrap();
    let c = Countries::open(&copy).unwrap();
    assert!(!c.refresh().unwrap(), "unchanged: not read again");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(&copy).unwrap().set_modified(later).unwrap();
    assert!(c.refresh().unwrap(), "changed: read again");
    std::fs::write(&copy, b"not a country file").unwrap();
    assert!(c.refresh().is_err());
    assert_eq!(c.country("8.8.8.8".parse().unwrap()).as_deref(), Some("US"), "the last good file still answers");
    std::fs::remove_dir_all(&dir).unwrap();
}
