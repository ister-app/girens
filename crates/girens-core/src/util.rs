//! Small helpers shared by the interface and by what is kept on disk.

use std::path::Path;

use girens_model::ItemId;

/// Replaces the file at `path` by `contents` in one step: whoever reads it,
/// also after a crash half way, finds the old file or the new one, never a
/// part of it. With `durable` the data is on the disk before the old file
/// goes, which costs a moment.
pub fn write_atomic(path: &Path, contents: &[u8], durable: bool) -> std::io::Result<()> {
    use std::io::Write;

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".new");
    let partial = std::path::PathBuf::from(partial);
    let written = (|| {
        let mut file = std::fs::File::create(&partial)?;
        file.write_all(contents)?;
        if durable {
            file.sync_all()?;
        }
        std::fs::rename(&partial, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// An id as part of a file name. Servers choose their ids, so anything but
/// letters, digits, `-` and `_` is written as `%` and two hex digits: a name
/// cannot leave its folder, and the `.` stays free for what follows the id.
pub fn id_file_name(id: ItemId) -> String {
    let mut name = String::new();
    for byte in id.as_str().bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            name.push(byte as char);
        } else {
            name.push_str(&format!("%{byte:02X}"));
        }
    }
    name
}

/// The id [`id_file_name`] wrote as `name`; `None` for anything else.
pub fn id_from_file_name(name: &str) -> Option<ItemId> {
    let mut bytes = Vec::with_capacity(name.len());
    let mut rest = name.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let hex = [rest.next()?, rest.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            bytes.push(byte);
        } else {
            return None;
        }
    }
    if bytes.is_empty() {
        return None;
    }
    Some(ItemId::new(std::str::from_utf8(&bytes).ok()?))
}

/// `3:07` or `1:02:03` for a duration in milliseconds.
pub fn format_duration(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Joins the details that are known into one line.
pub fn detail_line(details: impl IntoIterator<Item = Option<String>>) -> String {
    let details: Vec<String> = details.into_iter().flatten().collect();
    details.join(" · ")
}

/// The rating key at the end of `/library/metadata/<key>`.
pub fn rating_key_from_path(path: &str) -> Option<ItemId> {
    let key: u64 = path.trim_end_matches('/').rsplit('/').next()?.parse().ok()?;
    Some(key.into())
}

/// Seconds since 1970 for a moment written as ISO 8601 with its time zone
/// (`2026-01-02T03:04:05.678Z`, `2026-01-02T04:04:05+01:00`).
pub fn unix_seconds(timestamp: &str) -> Option<i64> {
    let (date, time) = timestamp.trim().split_once(['T', 't', ' '])?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);

    // The zone follows the time: `Z`, or a sign and hours with or without
    // minutes.
    let zone_at = time.find(['Z', 'z', '+', '-'])?;
    let (clock, zone) = time.split_at(zone_at);
    let offset = match zone {
        "Z" | "z" => 0,
        zone => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let digits: String = zone[1..].chars().filter(|char| *char != ':').collect();
            if !matches!(digits.len(), 2 | 4) || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let hours: i64 = digits[..2].parse().ok()?;
            let minutes: i64 = digits.get(2..4).map_or(Some(0), |part| part.parse().ok())?;
            sign * (hours * 3600 + minutes * 60)
        }
    };
    let mut clock = clock.splitn(3, ':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    // Parts of a second do not matter here.
    let second: i64 = match clock.next() {
        Some(second) => second.split(['.', ',']).next()?.parse().ok()?,
        None => 0,
    };
    let valid = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    if !valid {
        return None;
    }

    // Days since 1970 in the Gregorian calendar, counting years from March
    // so that the leap day comes last.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// A new random (version 4) UUID, written the usual way.
pub fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system gives random bytes");
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(187_000), "3:07");
        assert_eq!(format_duration(3_723_000), "1:02:03");
    }

    #[test]
    fn ids_stay_inside_their_folder_and_come_back_as_they_were() {
        // What servers hand out today reads as it is.
        assert_eq!(id_file_name(123.into()), "123");
        let uuid = "bff9d7c2-d8bb-458c-a04f-033e6ce2cf62";
        assert_eq!(id_file_name(uuid.into()), uuid);

        let odd = "../../etc/passwd.tmp";
        let name = id_file_name(odd.into());
        assert_eq!(name, "%2E%2E%2F%2E%2E%2Fetc%2Fpasswd%2Etmp");
        assert_eq!(id_from_file_name(&name), Some(odd.into()));
        assert_eq!(id_from_file_name(&id_file_name("é%".into())), Some("é%".into()));

        // Not an id: the description or the partial copy beside a copy.
        assert_eq!(id_from_file_name("123.json"), None);
        assert_eq!(id_from_file_name("123.tmp"), None);
        assert_eq!(id_from_file_name(""), None);
        assert_eq!(id_from_file_name("%2"), None);
    }

    #[test]
    fn a_file_is_replaced_in_one_step() {
        let path = std::env::temp_dir().join(format!("girens-util-test-{}", std::process::id()));
        write_atomic(&path, b"first", true).unwrap();
        write_atomic(&path, b"second", false).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        let mut partial = path.clone().into_os_string();
        partial.push(".new");
        assert!(!Path::new(&partial).exists());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn uuids_are_random_and_of_version_4() {
        let uuid = random_uuid();
        assert_eq!(uuid.len(), 36);
        assert_eq!(uuid.as_bytes()[14], b'4');
        assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert_eq!(uuid.matches('-').count(), 4);
        assert_ne!(uuid, random_uuid());
    }

    #[test]
    fn moments_are_read_with_their_time_zone() {
        assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_seconds("2026-12-21T15:31:05Z"), Some(1_797_867_065));
        assert_eq!(unix_seconds("2026-12-21T15:31:05.987654Z"), Some(1_797_867_065));
        assert_eq!(unix_seconds("2026-12-21T16:31:05+01:00"), Some(1_797_867_065));
        assert_eq!(unix_seconds("2026-12-21T10:01:05-0530"), Some(1_797_867_065));
        assert_eq!(unix_seconds("2024-02-29T12:00Z"), Some(1_709_208_000));
        assert_eq!(unix_seconds("2000-03-01T00:00:00Z"), Some(951_868_800));
        // Without a zone it is not a moment.
        assert_eq!(unix_seconds("2026-12-21T15:31:05"), None);
        assert_eq!(unix_seconds("2026-13-21T15:31:05Z"), None);
        assert_eq!(unix_seconds("yesterday"), None);
        assert_eq!(unix_seconds(""), None);
    }

    #[test]
    fn rating_keys() {
        assert_eq!(rating_key_from_path("/library/metadata/123"), Some(123.into()));
        assert_eq!(rating_key_from_path("/library/metadata/123/"), Some(123.into()));
        assert_eq!(rating_key_from_path("/library/sections"), None);
    }
}
