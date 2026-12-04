// 90 byte report: status, transaction id, remaining packets (2), protocol type,
// data size, class, id, 80 bytes of args, crc, reserved

pub const REPORT_LEN: usize = 90;
pub const ARGS_LEN: usize = 80;

pub const STORE_PERSISTENT: u8 = 0x01;
pub const STORE_VOLATILE: u8 = 0x00;

pub const MODE_NORMAL: u8 = 0x00;
pub const MODE_DRIVER: u8 = 0x03;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", content = "color", rename_all = "lowercase")]
pub enum LiveEffect {
    Off,
    Static([u8; 3]),
    Breathing(Option<[u8; 3]>),
    Spectrum,
    Custom,
    Other(u8),
}

impl LiveEffect {
    pub fn parse(args: &[u8; ARGS_LEN]) -> Self {
        let rgb = [args[6], args[7], args[8]];
        match args[2] {
            0x00 => LiveEffect::Off,
            0x01 => LiveEffect::Static(rgb),
            0x02 => LiveEffect::Breathing((args[3] == 0x01).then_some(rgb)),
            0x03 => LiveEffect::Spectrum,
            0x08 => LiveEffect::Custom,
            other => LiveEffect::Other(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    Busy,
    Ok,
    Failed,
    Timeout,
    NotSupported,
    Unknown(u8),
}

impl From<u8> for Status {
    fn from(b: u8) -> Self {
        match b {
            0x00 => Status::New,
            0x01 => Status::Busy,
            0x02 => Status::Ok,
            0x03 => Status::Failed,
            0x04 => Status::Timeout,
            0x05 => Status::NotSupported,
            other => Status::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub status: u8,
    pub transaction_id: u8,
    pub data_size: u8,
    pub class: u8,
    pub id: u8,
    pub args: [u8; ARGS_LEN],
}

impl Report {
    pub fn new(transaction_id: u8, class: u8, id: u8, data_size: u8) -> Self {
        Report { status: 0, transaction_id, data_size, class, id, args: [0; ARGS_LEN] }
    }

    pub fn with_args(mut self, args: &[u8]) -> Self {
        self.args[..args.len()].copy_from_slice(args);
        self
    }

    pub fn to_bytes(&self) -> [u8; REPORT_LEN] {
        let mut b = [0u8; REPORT_LEN];
        b[0] = self.status;
        b[1] = self.transaction_id;
        b[5] = self.data_size;
        b[6] = self.class;
        b[7] = self.id;
        b[8..88].copy_from_slice(&self.args);
        b[88] = checksum(&b);
        b
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < REPORT_LEN {
            return None;
        }
        let mut args = [0u8; ARGS_LEN];
        args.copy_from_slice(&b[8..88]);
        Some(Report { status: b[0], transaction_id: b[1], data_size: b[5], class: b[6], id: b[7], args })
    }

    pub fn status(&self) -> Status {
        Status::from(self.status)
    }

    pub fn answers(&self, request: &Report) -> bool {
        self.class == request.class && self.id == request.id
    }
}

pub fn checksum(b: &[u8; REPORT_LEN]) -> u8 {
    b[2..88].iter().fold(0, |acc, x| acc ^ x)
}

pub mod cmd {
    use super::Report;

    pub fn firmware(t: u8) -> Report {
        Report::new(t, 0x00, 0x81, 0x02)
    }
    pub fn serial(t: u8) -> Report {
        Report::new(t, 0x00, 0x82, 0x16)
    }
    pub fn get_polling(t: u8) -> Report {
        Report::new(t, 0x00, 0x85, 0x01)
    }
    pub fn set_polling(t: u8, code: u8) -> Report {
        Report::new(t, 0x00, 0x05, 0x01).with_args(&[code])
    }
    pub fn get_dpi(t: u8, store: u8) -> Report {
        Report::new(t, 0x04, 0x85, 0x07).with_args(&[store])
    }
    pub fn set_dpi(t: u8, store: u8, x: u16, y: u16) -> Report {
        let [xh, xl] = x.to_be_bytes();
        let [yh, yl] = y.to_be_bytes();
        Report::new(t, 0x04, 0x05, 0x07).with_args(&[store, xh, xl, yh, yl, 0, 0])
    }
    pub fn get_dpi_stages(t: u8, store: u8) -> Report {
        Report::new(t, 0x04, 0x86, 0x26).with_args(&[store])
    }
    pub fn set_dpi_stages(t: u8, store: u8, active: u8, stages: &[(u16, u16)]) -> Report {
        let mut r = Report::new(t, 0x04, 0x06, 0x26);
        r.args[0] = store;
        r.args[1] = active;
        r.args[2] = stages.len() as u8;
        for (i, (x, y)) in stages.iter().enumerate().take(5) {
            let o = 3 + i * 7;
            r.args[o] = i as u8 + 1;
            r.args[o + 1..o + 3].copy_from_slice(&x.to_be_bytes());
            r.args[o + 3..o + 5].copy_from_slice(&y.to_be_bytes());
        }
        r
    }
    pub fn battery(t: u8) -> Report {
        Report::new(t, 0x07, 0x80, 0x02)
    }
    pub fn charging(t: u8) -> Report {
        Report::new(t, 0x07, 0x84, 0x02)
    }
    pub fn get_brightness(t: u8, store: u8, led: u8) -> Report {
        Report::new(t, 0x0F, 0x84, 0x03).with_args(&[store, led])
    }
    pub fn set_brightness(t: u8, store: u8, led: u8, value: u8) -> Report {
        Report::new(t, 0x0F, 0x04, 0x03).with_args(&[store, led, value])
    }
    pub fn effect_off(t: u8, store: u8, led: u8) -> Report {
        Report::new(t, 0x0F, 0x02, 0x06).with_args(&[store, led, 0x00])
    }
    pub fn effect_static(t: u8, store: u8, led: u8, rgb: [u8; 3]) -> Report {
        Report::new(t, 0x0F, 0x02, 0x09).with_args(&[store, led, 0x01, 0, 0, 0x01, rgb[0], rgb[1], rgb[2]])
    }
    pub fn effect_spectrum(t: u8, store: u8, led: u8) -> Report {
        Report::new(t, 0x0F, 0x02, 0x06).with_args(&[store, led, 0x03])
    }
    pub fn get_effect(t: u8, store: u8, led: u8) -> Report {
        Report::new(t, 0x0F, 0x82, 0x0C).with_args(&[store, led])
    }
    pub fn led_effects(t: u8, led: u8) -> Report {
        Report::new(t, 0x0F, 0x81, 0x50).with_args(&[led])
    }
    pub fn get_device_mode(t: u8) -> Report {
        Report::new(t, 0x00, 0x84, 0x02)
    }
    pub fn set_device_mode(t: u8, mode: u8) -> Report {
        Report::new(t, 0x00, 0x04, 0x02).with_args(&[mode, 0x00])
    }
    pub fn effect_breathing_single(t: u8, store: u8, led: u8, rgb: [u8; 3]) -> Report {
        Report::new(t, 0x0F, 0x02, 0x09).with_args(&[store, led, 0x02, 0x01, 0, 0x01, rgb[0], rgb[1], rgb[2]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_request_bytes() {
        let b = cmd::firmware(0x1F).to_bytes();
        assert_eq!(b[1], 0x1F);
        assert_eq!(&b[5..8], &[0x02, 0x00, 0x81]);
        assert_eq!(b[88], 0x83);
    }

    #[test]
    fn set_dpi_is_big_endian() {
        let r = cmd::set_dpi(0x1F, STORE_PERSISTENT, 1600, 800);
        assert_eq!(&r.args[..7], &[0x01, 0x06, 0x40, 0x03, 0x20, 0, 0]);
    }

    #[test]
    fn roundtrip() {
        let r = cmd::set_dpi_stages(0x1F, 1, 2, &[(400, 400), (800, 800)]);
        let back = Report::from_bytes(&r.to_bytes()).unwrap();
        assert_eq!(back, r);
        assert_eq!(&back.args[3..10], &[1, 0x01, 0x90, 0x01, 0x90, 0, 0]);
        assert_eq!(&back.args[10..17], &[2, 0x03, 0x20, 0x03, 0x20, 0, 0]);
    }

    #[test]
    fn effect_read_and_mode_requests() {
        let r = cmd::get_effect(0x1F, STORE_VOLATILE, 0x04);
        assert_eq!((r.class, r.id, r.data_size), (0x0F, 0x82, 0x0C));
        assert_eq!(&r.args[..2], &[0x00, 0x04]);
        let m = cmd::set_device_mode(0x1F, MODE_NORMAL);
        assert_eq!((m.class, m.id, m.data_size), (0x00, 0x04, 0x02));
        assert_eq!(&m.args[..2], &[0x00, 0x00]);
        let e = cmd::led_effects(0x1F, 0x04);
        assert_eq!((e.class, e.id, e.data_size, e.args[0]), (0x0F, 0x81, 0x50, 0x04));
    }

    #[test]
    fn parses_live_effect_responses() {
        let mut args = [0u8; ARGS_LEN];
        args[..9].copy_from_slice(&[0x00, 0x04, 0x01, 0x00, 0x00, 0x01, 0x00, 0xff, 0x00]);
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Static([0, 255, 0]));
        args[2] = 0x00;
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Off);
        args[2] = 0x08;
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Custom);
        args[2] = 0x03;
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Spectrum);
        args[2] = 0x02;
        args[3] = 0x01;
        args[6..9].copy_from_slice(&[255, 0, 0]);
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Breathing(Some([255, 0, 0])));
        args[3] = 0x03;
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Breathing(None));
        args[2] = 0x04;
        assert_eq!(LiveEffect::parse(&args), LiveEffect::Other(0x04));
    }

    #[test]
    fn status_codes() {
        assert_eq!(Status::from(2), Status::Ok);
        assert_eq!(Status::from(5), Status::NotSupported);
    }
}
