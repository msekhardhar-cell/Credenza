//! The page of a menu that shows what is known about an item or a collection, for the user to change.

use std::path::Path;

use crate::edits::{Edit, Field, Target};

use super::{Action, Browse, Input, Page, Row, SettingsPages, SettingsRequest};

/// A field of what the menu is about.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Detail {
    pub(crate) field: Field,
    /// What it is now.
    pub(crate) value: Option<String>,
    /// What it is without the user.
    pub(crate) found: Option<String>,
    /// Whether the user entered something, if only that there is nothing.
    pub(crate) edited: bool,
}

impl SettingsPages {
    /// What the menu is about, and what is known about it.
    fn details(&self) -> Option<(&Target, &[Detail])> {
        let subject = self.subject.as_ref()?;
        Some((&subject.target, &subject.details))
    }

    pub(super) fn detail_rows(&self) -> Vec<Row> {
        let names = self.texts().details.field;
        let details = self.details().map_or(&[][..], |(_, details)| details);
        let rows = details.iter().map(|detail| {
            let value = self.shown_value(detail);
            Row::new(
                names(detail.field),
                Action::Open(Page::Detail(detail.field)),
            )
            .value(if detail.edited {
                format!("✎ {value}")
            } else {
                value
            })
        });
        rows.collect()
    }

    /// The value of a field as a row shows it.
    fn shown_value(&self, detail: &Detail) -> String {
        let texts = &self.texts().details;
        if !detail.field.is_image() || detail.value.is_none() {
            return one_line(detail.value.as_ref());
        }
        // The path says little.
        let value = if detail.edited {
            texts.own_image
        } else {
            texts.found_image
        };
        value.into()
    }

    /// What can be done about `field`.
    pub(super) fn detail_actions(&self, field: Field) -> Vec<Row> {
        let texts = &self.texts().details;
        let Some((target, detail)) = self.detail(field) else {
            return Vec::new();
        };
        let finish = |edit| Action::Finish(SettingsRequest::Edit(target.clone(), field, edit));
        let change = if field.is_image() {
            Row::new(texts.choose_image, Action::Browse(Browse::Image(field)))
        } else {
            Row::new(texts.change, Action::Open(Page::Text(Input::Detail(field))))
        };
        let mut rows = vec![change.value(self.shown_value(detail))];
        if field.can_be_empty() {
            rows.push(Row::new(texts.leave_empty, finish(Some(Edit::Empty))));
        }
        if detail.edited {
            let found = Detail {
                value: detail.found.clone(),
                edited: false,
                ..detail.clone()
            };
            rows.push(Row::new(texts.as_found, finish(None)).value(self.shown_value(&found)));
        }
        rows
    }

    /// Taking the image in `file` for `field`.
    pub(super) fn choose_image(&self, field: Field, file: &Path) -> Action {
        match self.details() {
            Some((target, _)) => {
                let image = Some(Edit::Image(file.into()));
                Action::Finish(SettingsRequest::Edit(target.clone(), field, image))
            }
            None => Action::Refuse(String::new()),
        }
    }

    fn detail(&self, field: Field) -> Option<(&Target, &Detail)> {
        let (target, details) = self.details()?;
        let mut details = details.iter();
        Some((target, details.find(|detail| detail.field == field)?))
    }

    /// The text to begin with when `field` is changed.
    pub(super) fn detail_text(&self, field: Field) -> String {
        let detail = self.detail(field);
        one_line(detail.and_then(|(_, detail)| detail.value.as_ref()))
    }

    /// What to ask for when `text` was entered for `field`, or why it cannot be.
    pub(super) fn enter_detail(
        &self,
        field: Field,
        text: Option<&str>,
    ) -> Result<SettingsRequest, &'static str> {
        let texts = &self.texts().details;
        let (target, _) = self.detail(field).ok_or("")?;
        let edit = match text {
            None if field.can_be_empty() => Edit::Empty,
            None => return Err(texts.needed),
            Some(text) if field == Field::Title && self.is_taken(text) => {
                return Err(self.texts().collections.taken);
            }
            Some(text) if field.accepts(text) => Edit::Text(text.into()),
            Some(_) => return Err(texts.no_number),
        };
        Ok(SettingsRequest::Edit(target.clone(), field, Some(edit)))
    }
}

/// `text` as it fits in a row, and in a line to type in.
fn one_line(text: Option<&String>) -> String {
    let words = text.map(|text| text.split_whitespace().collect::<Vec<_>>());
    words.unwrap_or_default().join(" ")
}
