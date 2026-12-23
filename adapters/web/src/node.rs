// Copyright 2023 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

use accesskit::{
    AriaCurrent, AutoComplete, HasPopup, Invalid, Live, Orientation, Rect, Role, SortDirection,
    Toggled,
};
use accesskit_consumer::NodeRef;
use std::borrow::Cow;

use crate::filters::filter;

pub(crate) type AttributeValue = Cow<'static, str>;

pub(crate) struct NodeWrapper<'a>(pub(crate) &'a NodeRef<'a>);

fn flag(value: bool) -> Option<AttributeValue> {
    value.then_some(Cow::Borrowed("true"))
}

fn boolean(value: Option<bool>) -> Option<AttributeValue> {
    value.map(|value| Cow::Borrowed(if value { "true" } else { "false" }))
}

fn number(value: Option<f64>) -> Option<AttributeValue> {
    value.map(|value| value.to_string().into())
}

fn count(value: Option<usize>) -> Option<AttributeValue> {
    value.map(|value| value.to_string().into())
}

fn one_based(value: Option<usize>) -> Option<AttributeValue> {
    count(value.map(|value| value + 1))
}

fn string(value: Option<&str>) -> Option<AttributeValue> {
    value.map(|value| value.to_string().into())
}

impl NodeWrapper<'_> {
    /// Text inputs are real form controls so that the browser's own text
    /// input machinery (virtual keyboards, password managers) applies
    /// to them. Everything else has no native behavior to conflict with
    /// the application's own input handling.
    pub(crate) fn tag(&self) -> &'static str {
        match self.0.role() {
            Role::MultilineTextInput => "textarea",
            Role::TextInput
            | Role::SearchInput
            | Role::DateInput
            | Role::DateTimeInput
            | Role::WeekInput
            | Role::MonthInput
            | Role::TimeInput
            | Role::EmailInput
            | Role::NumberInput
            | Role::PasswordInput
            | Role::PhoneNumberInput
            | Role::UrlInput
            | Role::EditableComboBox => "input",
            Role::Form => "form",
            _ => "div",
        }
    }

    pub(crate) fn is_form_control(&self) -> bool {
        matches!(self.tag(), "input" | "textarea")
    }

    /// Whether the node's value is stored in the element's `value` property.
    pub(crate) fn has_value_property(&self) -> bool {
        self.is_form_control()
    }

    /// Form controls can't have element children.
    pub(crate) fn is_leaf(&self) -> bool {
        self.is_form_control()
    }

    pub(crate) fn bounds(&self) -> Option<Rect> {
        self.0.bounding_box()
    }

    pub(crate) fn text_content(&self) -> Option<String> {
        if self.0.role() == Role::Label {
            self.0.value()
        } else {
            None
        }
    }

    /// The value of a form control, except for password inputs, where
    /// the tree only ever contains masking characters.
    pub(crate) fn value(&self) -> Option<String> {
        (self.has_value_property() && !self.0.is_password_input())
            .then(|| self.0.value().unwrap_or_default())
    }

    fn id(&self) -> Option<AttributeValue> {
        string(self.0.html_id())
    }

    fn input_type(&self) -> Option<AttributeValue> {
        (self.tag() == "input").then_some(Cow::Borrowed(if self.0.is_password_input() {
            "password"
        } else {
            "text"
        }))
    }

    fn input_mode(&self) -> Option<AttributeValue> {
        let mode = match self.0.role() {
            Role::EmailInput => "email",
            Role::NumberInput => "decimal",
            Role::PhoneNumberInput => "tel",
            Role::SearchInput => "search",
            Role::UrlInput => "url",
            _ => return None,
        };
        Some(Cow::Borrowed(mode))
    }

    fn autocomplete(&self) -> Option<AttributeValue> {
        let token = match self.0.role() {
            Role::PasswordInput => "current-password",
            Role::EmailInput => "email",
            Role::PhoneNumberInput => "tel",
            Role::UrlInput => "url",
            _ => return None,
        };
        Some(Cow::Borrowed(token))
    }

    fn role(&self) -> Option<AttributeValue> {
        let role = match self.0.role() {
            Role::EditableComboBox => "combobox",
            Role::SearchInput => "searchbox",
            _ if self.is_form_control() => return None,
            Role::Cell | Role::LayoutTableCell => "cell",
            Role::Image => "img",
            Role::Link => "link",
            Role::Row | Role::LayoutTableRow => "row",
            Role::ListItem => "listitem",
            Role::TreeItem => "treeitem",
            Role::ListBoxOption | Role::MenuListOption => "option",
            Role::MenuItem => "menuitem",
            Role::Paragraph => "paragraph",
            Role::CheckBox => "checkbox",
            Role::RadioButton => "radio",
            Role::Button | Role::DefaultButton | Role::DisclosureTriangle => "button",
            Role::RowHeader => "rowheader",
            Role::ColumnHeader => "columnheader",
            Role::RowGroup => "rowgroup",
            Role::List | Role::DescriptionList => "list",
            Role::Table | Role::LayoutTable => "table",
            Role::Switch => "switch",
            Role::Menu | Role::MenuListPopup => "menu",
            Role::Alert => "alert",
            Role::AlertDialog => "alertdialog",
            Role::Application => "application",
            Role::Article => "article",
            Role::Banner | Role::Header => "banner",
            Role::Blockquote => "blockquote",
            Role::Caption | Role::FigureCaption => "caption",
            Role::Code => "code",
            Role::ComboBox => "combobox",
            Role::Complementary => "complementary",
            Role::Comment => "comment",
            Role::ContentDeletion => "deletion",
            Role::ContentInsertion => "insertion",
            Role::ContentInfo | Role::Footer => "contentinfo",
            Role::Definition => "definition",
            Role::Dialog => "dialog",
            Role::Document | Role::Terminal => "document",
            Role::Emphasis => "emphasis",
            Role::Feed => "feed",
            Role::Figure => "figure",
            Role::Grid | Role::ListGrid => "grid",
            Role::GridCell => "gridcell",
            Role::Group | Role::Details | Role::Pane => "group",
            Role::Heading => "heading",
            Role::ListBox => "listbox",
            Role::Log => "log",
            Role::Main => "main",
            Role::Mark => "mark",
            Role::Marquee => "marquee",
            Role::Math => "math",
            Role::MenuBar => "menubar",
            Role::MenuItemCheckBox => "menuitemcheckbox",
            Role::MenuItemRadio => "menuitemradio",
            Role::Meter => "meter",
            Role::Navigation => "navigation",
            Role::Note => "note",
            Role::ProgressIndicator => "progressbar",
            Role::RadioGroup => "radiogroup",
            Role::Region => "region",
            Role::ScrollBar => "scrollbar",
            Role::Search => "search",
            Role::Section => "section",
            Role::Slider => "slider",
            Role::SpinButton => "spinbutton",
            Role::Splitter => "separator",
            Role::Status => "status",
            Role::Strong => "strong",
            Role::Suggestion => "suggestion",
            Role::Tab => "tab",
            Role::TabList => "tablist",
            Role::TabPanel => "tabpanel",
            Role::Term => "term",
            Role::Time => "time",
            Role::Timer => "timer",
            Role::Toolbar => "toolbar",
            Role::Tooltip => "tooltip",
            Role::Tree => "tree",
            Role::TreeGrid => "treegrid",
            Role::GraphicsDocument => "graphics-document",
            Role::GraphicsObject => "graphics-object",
            Role::GraphicsSymbol => "graphics-symbol",
            Role::DocAbstract => "doc-abstract",
            Role::DocAcknowledgements => "doc-acknowledgments",
            Role::DocAfterword => "doc-afterword",
            Role::DocAppendix => "doc-appendix",
            Role::DocBackLink => "doc-backlink",
            Role::DocBiblioEntry => "doc-biblioentry",
            Role::DocBibliography => "doc-bibliography",
            Role::DocBiblioRef => "doc-biblioref",
            Role::DocChapter => "doc-chapter",
            Role::DocColophon => "doc-colophon",
            Role::DocConclusion => "doc-conclusion",
            Role::DocCover => "doc-cover",
            Role::DocCredit => "doc-credit",
            Role::DocCredits => "doc-credits",
            Role::DocDedication => "doc-dedication",
            Role::DocEndnote => "doc-endnote",
            Role::DocEndnotes => "doc-endnotes",
            Role::DocEpigraph => "doc-epigraph",
            Role::DocEpilogue => "doc-epilogue",
            Role::DocErrata => "doc-errata",
            Role::DocExample => "doc-example",
            Role::DocFootnote => "doc-footnote",
            Role::DocForeword => "doc-foreword",
            Role::DocGlossary => "doc-glossary",
            Role::DocGlossRef => "doc-glossref",
            Role::DocIndex => "doc-index",
            Role::DocIntroduction => "doc-introduction",
            Role::DocNoteRef => "doc-noteref",
            Role::DocNotice => "doc-notice",
            Role::DocPageBreak => "doc-pagebreak",
            Role::DocPageFooter => "doc-pagefooter",
            Role::DocPageHeader => "doc-pageheader",
            Role::DocPageList => "doc-pagelist",
            Role::DocPart => "doc-part",
            Role::DocPreface => "doc-preface",
            Role::DocPrologue => "doc-prologue",
            Role::DocPullquote => "doc-pullquote",
            Role::DocQna => "doc-qna",
            Role::DocSubtitle => "doc-subtitle",
            Role::DocTip => "doc-tip",
            Role::DocToc => "doc-toc",
            _ => return None,
        };
        Some(Cow::Borrowed(role))
    }

    fn tabindex(&self) -> Option<AttributeValue> {
        (self.is_form_control() || self.0.is_focusable(&filter)).then_some(Cow::Borrowed("-1"))
    }

    fn aria_label(&self) -> Option<AttributeValue> {
        if self.0.role() == Role::Label {
            return None;
        }
        self.0.label().map(Cow::Owned)
    }

    fn aria_description(&self) -> Option<AttributeValue> {
        self.0.description().map(Cow::Owned)
    }

    fn aria_roledescription(&self) -> Option<AttributeValue> {
        string(self.0.role_description())
    }

    fn title(&self) -> Option<AttributeValue> {
        string(self.0.data().tooltip())
    }

    fn lang(&self) -> Option<AttributeValue> {
        string(self.0.data().language())
    }

    fn placeholder(&self) -> Option<AttributeValue> {
        self.is_form_control()
            .then(|| string(self.0.data().placeholder()))
            .flatten()
    }

    fn readonly(&self) -> Option<AttributeValue> {
        (self.is_form_control() && self.0.is_read_only_or_disabled()).then_some(Cow::Borrowed(""))
    }

    fn is_pressable(&self) -> bool {
        matches!(self.0.role(), Role::Button | Role::DefaultButton)
    }

    fn toggled(&self) -> Option<AttributeValue> {
        self.0.toggled().map(|value| {
            Cow::Borrowed(match value {
                Toggled::False => "false",
                Toggled::True => "true",
                Toggled::Mixed => "mixed",
            })
        })
    }

    fn aria_checked(&self) -> Option<AttributeValue> {
        if self.is_pressable() {
            return None;
        }
        self.toggled()
    }

    fn aria_pressed(&self) -> Option<AttributeValue> {
        if !self.is_pressable() {
            return None;
        }
        self.toggled()
    }

    fn aria_selected(&self) -> Option<AttributeValue> {
        boolean(self.0.is_selected())
    }

    fn aria_expanded(&self) -> Option<AttributeValue> {
        boolean(self.0.data().is_expanded())
    }

    fn aria_disabled(&self) -> Option<AttributeValue> {
        flag(self.0.is_disabled())
    }

    fn aria_readonly(&self) -> Option<AttributeValue> {
        flag(!self.is_form_control() && self.0.is_read_only_supported() && self.0.is_read_only())
    }

    fn aria_required(&self) -> Option<AttributeValue> {
        flag(self.0.is_required())
    }

    fn aria_invalid(&self) -> Option<AttributeValue> {
        self.0.data().invalid().map(|value| {
            Cow::Borrowed(match value {
                Invalid::True => "true",
                Invalid::Grammar => "grammar",
                Invalid::Spelling => "spelling",
            })
        })
    }

    fn aria_multiselectable(&self) -> Option<AttributeValue> {
        flag(self.0.is_multiselectable())
    }

    fn aria_modal(&self) -> Option<AttributeValue> {
        flag(self.0.is_modal())
    }

    fn aria_busy(&self) -> Option<AttributeValue> {
        flag(self.0.is_busy())
    }

    fn aria_live(&self) -> Option<AttributeValue> {
        // The implicit value is only overridden by an explicit one.
        self.0.data().live().map(|value| {
            Cow::Borrowed(match value {
                Live::Off => "off",
                Live::Polite => "polite",
                Live::Assertive => "assertive",
            })
        })
    }

    fn aria_atomic(&self) -> Option<AttributeValue> {
        flag(self.0.is_live_atomic())
    }

    fn aria_haspopup(&self) -> Option<AttributeValue> {
        self.0.has_popup().map(|value| {
            Cow::Borrowed(match value {
                HasPopup::Menu => "menu",
                HasPopup::Listbox => "listbox",
                HasPopup::Tree => "tree",
                HasPopup::Grid => "grid",
                HasPopup::Dialog => "dialog",
            })
        })
    }

    fn aria_current(&self) -> Option<AttributeValue> {
        self.0.aria_current().map(|value| {
            Cow::Borrowed(match value {
                AriaCurrent::False => "false",
                AriaCurrent::True => "true",
                AriaCurrent::Page => "page",
                AriaCurrent::Step => "step",
                AriaCurrent::Location => "location",
                AriaCurrent::Date => "date",
                AriaCurrent::Time => "time",
            })
        })
    }

    fn aria_autocomplete(&self) -> Option<AttributeValue> {
        self.0.data().auto_complete().map(|value| {
            Cow::Borrowed(match value {
                AutoComplete::Inline => "inline",
                AutoComplete::List => "list",
                AutoComplete::Both => "both",
            })
        })
    }

    fn aria_orientation(&self) -> Option<AttributeValue> {
        self.0.data().orientation().map(|value| {
            Cow::Borrowed(match value {
                Orientation::Horizontal => "horizontal",
                Orientation::Vertical => "vertical",
            })
        })
    }

    fn aria_sort(&self) -> Option<AttributeValue> {
        self.0.sort_direction().map(|value| {
            Cow::Borrowed(match value {
                SortDirection::Ascending => "ascending",
                SortDirection::Descending => "descending",
                SortDirection::Other => "other",
            })
        })
    }

    fn aria_level(&self) -> Option<AttributeValue> {
        count(self.0.level())
    }

    fn aria_setsize(&self) -> Option<AttributeValue> {
        count(self.0.size_of_set())
    }

    fn aria_posinset(&self) -> Option<AttributeValue> {
        one_based(self.0.position_in_set())
    }

    fn aria_rowcount(&self) -> Option<AttributeValue> {
        count(self.0.data().row_count())
    }

    fn aria_colcount(&self) -> Option<AttributeValue> {
        count(self.0.data().column_count())
    }

    fn aria_rowindex(&self) -> Option<AttributeValue> {
        one_based(self.0.data().row_index())
    }

    fn aria_colindex(&self) -> Option<AttributeValue> {
        one_based(self.0.data().column_index())
    }

    fn aria_rowspan(&self) -> Option<AttributeValue> {
        count(self.0.data().row_span())
    }

    fn aria_colspan(&self) -> Option<AttributeValue> {
        count(self.0.data().column_span())
    }

    fn aria_keyshortcuts(&self) -> Option<AttributeValue> {
        string(self.0.data().keyboard_shortcut())
    }

    fn aria_valuemin(&self) -> Option<AttributeValue> {
        number(self.0.min_numeric_value())
    }

    fn aria_valuemax(&self) -> Option<AttributeValue> {
        number(self.0.max_numeric_value())
    }

    fn aria_valuenow(&self) -> Option<AttributeValue> {
        number(self.0.numeric_value())
    }

    fn aria_valuetext(&self) -> Option<AttributeValue> {
        if self.has_value_property() || self.0.role() == Role::Label {
            return None;
        }
        string(self.0.raw_value())
    }

    /// The attributes that are present, in the order of [`ATTRIBUTES`].
    pub(crate) fn attributes(&self) -> Vec<(u8, AttributeValue)> {
        ATTRIBUTES
            .iter()
            .enumerate()
            .filter_map(|(index, (_, getter))| getter(self).map(|value| (index as u8, value)))
            .collect()
    }
}

type Getter = for<'a, 'b> fn(&'a NodeWrapper<'b>) -> Option<AttributeValue>;

macro_rules! attributes {
    ($(($name:literal, $getter:ident)),+ $(,)?) => {
        pub(crate) const ATTRIBUTES: &[(&str, Getter)] = &[$(($name, |node| node.$getter())),+];
    };
}

attributes! {
    ("id", id),
    ("type", input_type),
    ("inputmode", input_mode),
    ("autocomplete", autocomplete),
    ("role", role),
    ("tabindex", tabindex),
    ("aria-label", aria_label),
    ("aria-description", aria_description),
    ("aria-roledescription", aria_roledescription),
    ("title", title),
    ("lang", lang),
    ("placeholder", placeholder),
    ("readonly", readonly),
    ("aria-checked", aria_checked),
    ("aria-pressed", aria_pressed),
    ("aria-selected", aria_selected),
    ("aria-expanded", aria_expanded),
    ("aria-disabled", aria_disabled),
    ("aria-readonly", aria_readonly),
    ("aria-required", aria_required),
    ("aria-invalid", aria_invalid),
    ("aria-multiselectable", aria_multiselectable),
    ("aria-modal", aria_modal),
    ("aria-busy", aria_busy),
    ("aria-live", aria_live),
    ("aria-atomic", aria_atomic),
    ("aria-haspopup", aria_haspopup),
    ("aria-current", aria_current),
    ("aria-autocomplete", aria_autocomplete),
    ("aria-orientation", aria_orientation),
    ("aria-sort", aria_sort),
    ("aria-level", aria_level),
    ("aria-setsize", aria_setsize),
    ("aria-posinset", aria_posinset),
    ("aria-rowcount", aria_rowcount),
    ("aria-colcount", aria_colcount),
    ("aria-rowindex", aria_rowindex),
    ("aria-colindex", aria_colindex),
    ("aria-rowspan", aria_rowspan),
    ("aria-colspan", aria_colspan),
    ("aria-keyshortcuts", aria_keyshortcuts),
    ("aria-valuemin", aria_valuemin),
    ("aria-valuemax", aria_valuemax),
    ("aria-valuenow", aria_valuenow),
    ("aria-valuetext", aria_valuetext),
}
