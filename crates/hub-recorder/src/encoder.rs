//! Which encoder makes the videos. Only graphics cards do that without taking anything from a
//! game, so there is none that uses the processor.

use gstreamer as gst;
use gstreamer::prelude::*;

/// How large a video gets at most, in kilobits a second.
const BITRATE: u32 = 12_000;
/// How many frames there are from one that can be gone to until the next.
const KEYFRAMES: u32 = 120;
/// How long a graphics card has to show that it can do it.
const TRIAL: gst::ClockTime = gst::ClockTime::from_seconds(4);

/// Has an encoder with what it is set to, for trying things where no graphics card is.
const NAMED: &str = "HUB_RECORDER_ENCODER";

/// How an encoder is written in a pipeline, with what it is set to.
pub(crate) type Encoder = String;

/// The name of an encoder, if it is one to try, with its place in the order to try them in.
fn place(name: &str) -> Option<u8> {
    match name {
        "nvh264enc" => Some(0),
        // On a machine with two cards, the second has one of its own: varenderD129h264enc.
        _ if name.starts_with("va") && name.ends_with("h264enc") => Some(1),
        _ if name.starts_with("va") && name.ends_with("h264lpenc") => Some(2),
        _ => None,
    }
}

/// `name` with what it is set to.
fn written(name: &str) -> Encoder {
    if name.starts_with("nv") {
        format!("{name} rc-mode=vbr bitrate={BITRATE} gop-size={KEYFRAMES}")
    } else {
        format!("{name} rate-control=vbr bitrate={BITRATE} key-int-max={KEYFRAMES}")
    }
}

/// The names among `names` to try, in order.
fn in_order(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut known: Vec<_> = names
        .into_iter()
        .filter_map(|name| Some((place(&name)?, name)))
        .collect();
    known.sort();
    known.into_iter().map(|(_, name)| name).collect()
}

/// The first that works. That there is one says nothing: drivers may do less than they say.
pub(crate) fn find() -> Option<Encoder> {
    if let Ok(named) = std::env::var(NAMED) {
        tracing::warn!(encoder = named, "this encoder is for trials");
        return Some(named);
    }
    let kind = gst::ElementFactoryType::VIDEO_ENCODER;
    let factories = gst::ElementFactory::factories_with_type(kind, gst::Rank::NONE);
    let names = factories.iter().map(|factory| factory.name().to_string());
    let found = in_order(names).into_iter().find(|name| works(name));
    tracing::info!(encoder = found, "looked for a video encoder");
    found.map(|name| written(&name))
}

fn works(name: &str) -> bool {
    let encoder = written(name);
    let trial = format!(
        "videotestsrc num-buffers=3 ! video/x-raw,format=NV12,width=640,height=360 \
         ! {encoder} ! fakesink"
    );
    let Ok(pipeline) = gst::parse::launch(&trial) else {
        return false;
    };
    let ends = [gst::MessageType::Eos, gst::MessageType::Error];
    let started = pipeline.set_state(gst::State::Playing);
    let bus = pipeline.bus().filter(|_| started.is_ok());
    let end = bus.and_then(|bus| bus.timed_pop_filtered(TRIAL, &ends));
    let _ = pipeline.set_state(gst::State::Null);
    end.is_some_and(|end| end.type_() == gst::MessageType::Eos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_come_in_order_and_processors_not_at_all() {
        let names = [
            "x264enc",
            "varenderD129h264enc",
            "vah264lpenc",
            "nvh265enc",
            "openh264enc",
            "vah264enc",
            "nvh264enc",
            "vaapih264dec",
        ];
        let order = in_order(names.map(Into::into));
        let expected = [
            "nvh264enc",
            "vah264enc",
            "varenderD129h264enc",
            "vah264lpenc",
        ];
        assert_eq!(order, expected);
    }
}
