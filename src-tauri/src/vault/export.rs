use super::model::Document;
use crate::error::{AppError, Result};
use std::collections::HashMap;
use zeroize::Zeroizing;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Bitwarden,
    Keepass,
}

impl Format {
    pub fn filename(self) -> &'static str {
        match self {
            Self::Bitwarden => "kvault-bitwarden.csv",
            Self::Keepass => "kvault-keepass.csv",
        }
    }

    pub fn encode(self, doc: &Document) -> Result<(Zeroizing<Vec<u8>>, usize)> {
        let tables: HashMap<_, _> = doc
            .tables
            .iter()
            .filter(|t| !t.deleted)
            .map(|t| (t.id.as_str(), t.name.as_str()))
            .collect();
        let mut bytes = Zeroizing::new(Vec::new());
        let mut writer = csv::Writer::from_writer(&mut *bytes);
        let header = match self {
            Self::Bitwarden => {
                "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp"
            }
            Self::Keepass => "Group,Title,User Name,Password,URL,Notes",
        };
        writer
            .write_record(header.split(','))
            .map_err(AppError::storage)?;
        let mut count = 0;
        for e in doc.entries.iter().filter(|e| !e.deleted) {
            let Some(&group) = tables.get(e.table_id.as_str()) else {
                continue;
            };
            match self {
                Self::Bitwarden => writer.write_record([
                    group, "", "login", &e.key, &e.notes, "", "0", "", "", &e.value, "",
                ]),
                Self::Keepass => writer.write_record([group, &e.key, "", &e.value, "", &e.notes]),
            }
            .map_err(AppError::storage)?;
            count += 1;
        }
        writer.flush().map_err(AppError::storage)?;
        drop(writer);
        if count == 0 {
            return Err(AppError::invalid("没有可导出的密钥"));
        }
        Ok((bytes, count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports_only_live_records_across_tables() {
        let mut doc = Document::default();
        assert!(Format::Bitwarden.encode(&doc).is_err());
        for i in 0..4 {
            doc.tables.push(super::super::model::Table {
                id: i.to_string(),
                name: format!("表,{i}"),
                deleted: i == 2,
                sort_order: 0,
                created_at: 0,
                updated_at: 0,
            });
            doc.entries.push(super::super::model::Entry {
                id: i.to_string(),
                table_id: i.to_string(),
                key: "key".into(),
                value: " a,\"b\"\r\nc ".into(),
                notes: "说明\n二".into(),
                deleted: i == 3,
                sort_order: 0,
                created_at: 0,
                updated_at: 0,
            });
        }
        for format in [Format::Bitwarden, Format::Keepass] {
            let (data, n) = format.encode(&doc).unwrap();
            assert_eq!(n, 2);
            let mut reader = csv::Reader::from_reader(data.as_slice());
            let rows = reader
                .records()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(rows.len(), 2);
            for (i, row) in rows.iter().enumerate() {
                let group = format!("表,{i}");
                let expected = match format {
                    Format::Bitwarden => vec![
                        group.as_str(),
                        "",
                        "login",
                        "key",
                        "说明\n二",
                        "",
                        "0",
                        "",
                        "",
                        " a,\"b\"\r\nc ",
                        "",
                    ],
                    Format::Keepass => {
                        vec![group.as_str(), "key", "", " a,\"b\"\r\nc ", "", "说明\n二"]
                    }
                };
                assert_eq!(row.iter().collect::<Vec<_>>(), expected);
            }
        }
    }
}
