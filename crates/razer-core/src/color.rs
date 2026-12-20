use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    pub fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Scale by `percent` (0..=100), used to dim zones inside a custom frame.
    pub fn scaled(self, percent: u8) -> Self {
        let p = percent.min(100) as u16;
        let s = |c: u8| ((c as u16 * p) / 100) as u8;
        Rgb::new(s(self.r), s(self.g), s(self.b))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb {
    type Err = String;

    /// Accepts `#rrggbb`, `rrggbb`, `r,g,b` or a few colour names.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        let named = match s.to_ascii_lowercase().as_str() {
            "black" | "off" => Some(Rgb::new(0, 0, 0)),
            "white" => Some(Rgb::new(255, 255, 255)),
            "red" => Some(Rgb::new(255, 0, 0)),
            "green" | "razer" => Some(Rgb::new(0, 255, 0)),
            "blue" => Some(Rgb::new(0, 0, 255)),
            "yellow" => Some(Rgb::new(255, 255, 0)),
            "cyan" => Some(Rgb::new(0, 255, 255)),
            "magenta" | "purple" => Some(Rgb::new(255, 0, 255)),
            "orange" => Some(Rgb::new(255, 128, 0)),
            _ => None,
        };
        if let Some(c) = named {
            return Ok(c);
        }
        if s.contains(',') {
            let parts: Vec<_> = s.split(',').map(|p| p.trim().parse::<u8>()).collect();
            if let [Ok(r), Ok(g), Ok(b)] = parts.as_slice() {
                return Ok(Rgb::new(*r, *g, *b));
            }
            return Err(format!(
                "invalid colour '{s}', expected r,g,b with values 0-255"
            ));
        }
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let v = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
            return Ok(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8));
        }
        Err(format!(
            "invalid colour '{s}', expected #rrggbb, r,g,b or a name"
        ))
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_forms() {
        assert_eq!("#ff8000".parse::<Rgb>().unwrap(), Rgb::new(255, 128, 0));
        assert_eq!("00ff00".parse::<Rgb>().unwrap(), Rgb::new(0, 255, 0));
        assert_eq!("10, 20,30".parse::<Rgb>().unwrap(), Rgb::new(10, 20, 30));
        assert_eq!("Blue".parse::<Rgb>().unwrap(), Rgb::new(0, 0, 255));
        assert!("#12345".parse::<Rgb>().is_err());
        assert!("1,2,300".parse::<Rgb>().is_err());
    }

    #[test]
    fn scaling() {
        assert_eq!(Rgb::new(200, 100, 50).scaled(50), Rgb::new(100, 50, 25));
        assert_eq!(Rgb::new(200, 100, 50).scaled(150), Rgb::new(200, 100, 50));
    }
}
