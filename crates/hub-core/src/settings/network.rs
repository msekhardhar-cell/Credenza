//! Networks: which one to be in, and how (ADR-0095).

use std::net::Ipv4Addr;

use crate::network::{
    KeptNetwork, Link, Network, NetworkRequest, OwnAddress, Wifi, WifiId, WifiNetwork,
    WifiSecurity, read_address, read_addresses,
};

use super::{Action, Input, Page, Row, SettingsPages, SettingsRequest, ViewControl, ViewIcon};

/// An address while it is being set up, in which something can still be missing.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(super) struct AddressDraft {
    /// Whether it is not the one that the network gives.
    is_own: bool,
    address: Option<(Ipv4Addr, u8)>,
    gateway: Option<Ipv4Addr>,
    dns: Vec<Ipv4Addr>,
}

/// A part of it that is typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AddressPart {
    Address,
    Gateway,
    Dns,
}

/// What has focus on a page whose rows come and go by themselves.
pub(super) enum Focused {
    Network(WifiId),
    /// The row that is so many from the end.
    FromEnd(usize),
}

impl AddressDraft {
    fn new(own: Option<&OwnAddress>, is_own: bool) -> Self {
        Self {
            is_own,
            address: own.map(|own| (own.address, own.prefix)),
            gateway: own.and_then(|own| own.gateway),
            dns: own.map(|own| own.dns.clone()).unwrap_or_default(),
        }
    }

    pub(super) fn text(&self, part: AddressPart) -> String {
        let shown = |address: &Ipv4Addr| address.to_string();
        match part {
            AddressPart::Address => {
                let shown = |(address, prefix)| format!("{address}/{prefix}");
                self.address.map(shown).unwrap_or_default()
            }
            AddressPart::Gateway => self.gateway.as_ref().map(shown).unwrap_or_default(),
            AddressPart::Dns => {
                let all: Vec<_> = self.dns.iter().map(shown).collect();
                all.join(", ")
            }
        }
    }
}

/// Whether there is anything to do about the network with this `id` but to connect to it.
pub(super) fn has_page(network: &Network, id: &WifiId) -> bool {
    find(network, id).is_some_and(|network| network.kept.is_some() || network.link != Link::Apart)
}

fn find<'a>(network: &'a Network, id: &WifiId) -> Option<&'a WifiNetwork> {
    let mut networks = network.wifi.iter().flat_map(|wifi| &wifi.networks);
    networks.find(|network| network.id == *id)
}

fn request(request: NetworkRequest) -> Action {
    Action::Request(SettingsRequest::Network(request))
}

impl SettingsPages {
    pub(super) fn network(&self) -> Vec<Row> {
        let texts = &self.texts().network;
        let Some(network) = &self.preferences.network else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        if network.sign_in.is_some() {
            rows.push(Row::new(texts.sign_in, request(NetworkRequest::SignIn)));
        }
        if let Some(is_connected) = network.cable {
            let value = match is_connected {
                true => texts.connected,
                false => texts.not_connected,
            };
            rows.push(Row::new(texts.cable, Action::Nothing).value(value));
        }
        if let Some(wifi) = &network.wifi {
            rows.extend(self.wifi(wifi));
        }
        rows
    }

    fn wifi(&self, wifi: &Wifi) -> Vec<Row> {
        let texts = &self.texts().network;
        let switch = match wifi.is_blocked {
            true => Action::Refuse(texts.blocked.into()),
            false => request(NetworkRequest::Wifi(!wifi.is_on)),
        };
        let is_on = wifi.is_on && !wifi.is_blocked;
        let mut rows = vec![Row::new(texts.wifi, switch).control(ViewControl::Switch(is_on))];
        if is_on {
            rows.extend(wifi.networks.iter().map(|network| self.wifi_row(network)));
            let hidden = Action::Open(Page::Text(Input::HiddenName));
            rows.push(Row::new(texts.hidden, hidden));
        }
        rows
    }

    /// The row of one in the list.
    fn wifi_row(&self, network: &WifiNetwork) -> Row {
        let texts = &self.texts().network;
        let id = &network.id;
        let action = if network.kept.is_some() || network.link != Link::Apart {
            Action::Open(Page::Wifi(id.clone()))
        } else {
            match id.security {
                WifiSecurity::Open => request(NetworkRequest::Join(id.clone(), None)),
                WifiSecurity::Password => Action::Open(Page::Text(Input::WifiPassword(id.clone()))),
                WifiSecurity::Other => Action::Refuse(texts.other_security.into()),
            }
        };
        let value = match (network.link, network.strength) {
            (Link::Connected, _) => texts.connected,
            (Link::Connecting, _) => texts.connecting,
            (Link::Apart, None) => texts.out_of_reach,
            (Link::Apart, Some(_)) => "",
        };
        let is_locked = id.security != WifiSecurity::Open;
        let icon = ViewIcon::Wifi(network.strength.unwrap_or(0), is_locked);
        Row::new(id.title(), action).value(value).icon(icon)
    }

    /// What can be done about one that is known or in use.
    pub(super) fn wifi_rows(&self, id: &WifiId) -> Vec<Row> {
        let texts = &self.texts().network;
        let network = self.preferences.network.as_ref();
        let Some(network) = network.and_then(|network| find(network, id)) else {
            return Vec::new();
        };
        let join = || request(NetworkRequest::Join(id.clone(), None));
        let mut rows = vec![match (network.link, network.strength) {
            (Link::Connected, _) => Row::new(texts.disconnect, request(NetworkRequest::Leave)),
            (Link::Connecting, _) => {
                Row::new(texts.disconnect, request(NetworkRequest::Leave)).value(texts.connecting)
            }
            (Link::Apart, Some(_)) => Row::new(texts.connect, join()),
            (Link::Apart, None) => {
                let refuse = Action::Refuse(texts.out_of_reach.into());
                Row::new(texts.connect, refuse).value(texts.out_of_reach)
            }
        }];
        let kept = network.kept.as_ref().filter(|kept| kept.can_change);
        let Some(kept) = kept else {
            return rows;
        };
        if id.security == WifiSecurity::Password {
            let enter = Action::Open(Page::Text(Input::WifiPassword(id.clone())));
            rows.push(Row::new(texts.password, enter));
        }
        let other = NetworkRequest::JoinItself(id.clone(), !kept.joins_itself);
        let switch = ViewControl::Switch(kept.joins_itself);
        rows.push(Row::new(texts.joins_itself, request(other)).control(switch));
        let address = Action::Open(Page::Address(id.clone()));
        rows.push(Row::new(texts.address, address).value(self.address_in(network, kept)));
        let forget = SettingsRequest::Network(NetworkRequest::Forget(id.clone()));
        rows.push(Row::new(texts.forget, Action::Finish(forget)));
        rows
    }

    /// The address that this machine has or is to have in `network`.
    fn address_in(&self, network: &WifiNetwork, kept: &KeptNetwork) -> String {
        let known = kept.address.as_ref().or(network.now.as_ref());
        let automatic = || self.texts().network.automatic.into();
        known.map_or_else(automatic, |known| known.address.to_string())
    }

    /// What the page for the address begins with. One that the network gave is a good start for
    /// an own one.
    pub(super) fn address_of(&self, id: &WifiId) -> AddressDraft {
        let network = self.preferences.network.as_ref();
        let network = network.and_then(|network| find(network, id));
        let own = network.and_then(|network| network.kept.as_ref()?.address.as_ref());
        let now = network.and_then(|network| network.now.as_ref());
        AddressDraft::new(own.or(now), own.is_some())
    }

    pub(super) fn address_rows(&self, id: &WifiId) -> Vec<Row> {
        let texts = &self.texts().network;
        let draft = &self.address;
        let other = AddressDraft {
            is_own: !draft.is_own,
            ..draft.clone()
        };
        let automatic = Row::new(texts.automatic, Action::Draft(other));
        let mut rows = vec![automatic.control(ViewControl::Switch(!draft.is_own))];
        let part = |label: &str, part| {
            let value = match draft.text(part) {
                text if text.is_empty() => self.texts().settings.not_set.into(),
                text => text,
            };
            Row::new(label, Action::Open(Page::Text(Input::Address(part)))).value(value)
        };
        if draft.is_own {
            rows.push(part(texts.address, AddressPart::Address));
            rows.push(part(texts.gateway, AddressPart::Gateway));
            rows.push(part(texts.dns, AddressPart::Dns));
        }
        let own = draft.address.map(|(address, prefix)| OwnAddress {
            address,
            prefix,
            gateway: draft.gateway,
            dns: draft.dns.clone(),
        });
        let apply = if draft.is_own && own.is_none() {
            Action::Refuse(texts.needs_address.into())
        } else {
            let own = own.filter(|_| draft.is_own);
            let address = NetworkRequest::Address(id.clone(), own);
            Action::Finish(SettingsRequest::Network(address))
        };
        rows.push(Row::new(texts.apply, apply));
        rows
    }

    /// Takes the `text` typed for a part of the address, or says what is wrong with it.
    pub(super) fn enter_address(
        &mut self,
        part: AddressPart,
        text: Option<&str>,
    ) -> Result<(), &'static str> {
        let wrong = self.texts().network.wrong_address;
        let text = text.unwrap_or_default();
        match part {
            _ if text.is_empty() => match part {
                AddressPart::Address => self.address.address = None,
                AddressPart::Gateway => self.address.gateway = None,
                AddressPart::Dns => self.address.dns.clear(),
            },
            AddressPart::Address => self.address.address = Some(read_address(text).ok_or(wrong)?),
            AddressPart::Gateway => self.address.gateway = Some(text.parse().map_err(|_| wrong)?),
            AddressPart::Dns => self.address.dns = read_addresses(text).ok_or(wrong)?,
        }
        Ok(())
    }

    /// What is being typed, where one text follows another or it is of one of many networks.
    pub(super) fn network_note(&self, input: &Input) -> String {
        let texts = &self.texts().network;
        match input {
            Input::WifiPassword(id) => (texts.password_for)(&id.title()),
            Input::HiddenName => texts.name.into(),
            Input::HiddenPassword(name) => (texts.password_for)(name),
            Input::Address(AddressPart::Address) => texts.address.into(),
            Input::Address(AddressPart::Gateway) => texts.gateway.into(),
            Input::Address(AddressPart::Dns) => texts.dns.into(),
            _ => String::new(),
        }
    }

    /// Where focus is on the page with the networks, if that is open.
    pub(super) fn focused_network(&self) -> Option<Focused> {
        let (_, focused) = self.pages.iter().find(|(page, _)| *page == Page::Network)?;
        let rows = self.network().len();
        let first = self.first_network();
        let wifi = self.preferences.network.as_ref()?.wifi.as_ref()?;
        match focused.checked_sub(first?) {
            Some(at) if at < wifi.networks.len() => {
                Some(Focused::Network(wifi.networks[at].id.clone()))
            }
            Some(_) => Some(Focused::FromEnd(rows - focused)),
            None => None,
        }
    }

    /// Keeps focus there on what it was on, as the list is in another order all the time.
    /// Another one would be connected to by confirming once more.
    pub(super) fn follow_network(&mut self, focused: &Focused) {
        let rows = self.network().len();
        let row = match focused {
            Focused::FromEnd(at) => rows.checked_sub(*at),
            Focused::Network(id) => {
                let network = self.preferences.network.as_ref();
                let wifi = network.and_then(|network| network.wifi.as_ref());
                let at = wifi.and_then(|wifi| wifi.networks.iter().position(|of| of.id == *id));
                at.zip(self.first_network()).map(|(at, first)| at + first)
            }
        };
        let mut pages = self.pages.iter_mut();
        let page = pages.find(|(page, _)| *page == Page::Network);
        if let (Some(row), Some((_, focused))) = (row, page) {
            *focused = row;
        }
    }

    /// The row of the first network, if they are listed.
    fn first_network(&self) -> Option<usize> {
        let network = self.preferences.network.as_ref()?;
        let wifi = network.wifi.as_ref()?;
        let before = usize::from(network.sign_in.is_some()) + usize::from(network.cable.is_some());
        (wifi.is_on && !wifi.is_blocked).then_some(before + 1)
    }
}
