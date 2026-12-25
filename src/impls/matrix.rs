use super::util::*;
use crate::bindings::{Kind, Throw};
use crate::h;
use crate::host::{self, Backing};
use crate::impls::Entry;

#[derive(Clone, Copy)]
pub struct Matrix {
  pub m: [f64; 16],
  pub is_2d: bool,
}

const IDENTITY: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

impl Matrix {
  fn identity() -> Self {
    Matrix { m: IDENTITY, is_2d: true }
  }

  fn from_2d(values: &[f64; 6]) -> Self {
    let [a, b, c, d, e, f] = *values;
    Matrix { m: [a, b, 0.0, 0.0, c, d, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, e, f, 0.0, 1.0], is_2d: true }
  }

  fn multiply(&self, other: &Matrix) -> Matrix {
    let mut out = [0.0; 16];
    for column in 0..4 {
      for row in 0..4 {
        out[column * 4 + row] = (0..4).map(|k| self.m[k * 4 + row] * other.m[column * 4 + k]).sum();
      }
    }
    Matrix { m: out, is_2d: self.is_2d && other.is_2d }
  }

  fn is_identity(&self) -> bool {
    self.m == IDENTITY
  }

  fn inverse(&self) -> Matrix {
    let m = &self.m;
    let mut inv = [0.0; 16];
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
    let determinant = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if determinant == 0.0 || !determinant.is_finite() {
      return Matrix { m: [f64::NAN; 16], is_2d: false };
    }
    Matrix { m: inv.map(|value| value / determinant), is_2d: self.is_2d }
  }

  fn translated(&self, x: f64, y: f64, z: f64) -> Matrix {
    let mut t = Matrix::identity();
    t.m[12] = x;
    t.m[13] = y;
    t.m[14] = z;
    t.is_2d = z == 0.0;
    self.multiply(&t)
  }

  fn scaled(&self, sx: f64, sy: f64, sz: f64, ox: f64, oy: f64, oz: f64) -> Matrix {
    let mut s = Matrix::identity();
    s.m[0] = sx;
    s.m[5] = sy;
    s.m[10] = sz;
    s.is_2d = sz == 1.0 && oz == 0.0;
    self.translated(ox, oy, oz).multiply(&s).translated(-ox, -oy, -oz)
  }

  fn rotated_axis(&self, x: f64, y: f64, z: f64, degrees: f64) -> Matrix {
    let length = (x * x + y * y + z * z).sqrt();
    if length == 0.0 {
      return *self;
    }
    let (x, y, z) = (x / length, y / length, z / length);
    let (sin, cos) = sin_cos_degrees(degrees);
    let t = 1.0 - cos;
    let r = Matrix {
      m: [
        cos + x * x * t,
        y * x * t + z * sin,
        z * x * t - y * sin,
        0.0,
        x * y * t - z * sin,
        cos + y * y * t,
        z * y * t + x * sin,
        0.0,
        x * z * t + y * sin,
        y * z * t - x * sin,
        cos + z * z * t,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
      ],
      is_2d: x == 0.0 && y == 0.0,
    };
    self.multiply(&r)
  }

  fn skewed(&self, sx: f64, sy: f64) -> Matrix {
    let mut s = Matrix::identity();
    s.m[4] = sx.to_radians().tan();
    s.m[1] = sy.to_radians().tan();
    self.multiply(&s)
  }
}

fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
  let octants = degrees / 45.0;
  if octants.is_finite() && octants.fract() == 0.0 {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    return match (octants as i64).rem_euclid(8) {
      0 => (0.0, 1.0),
      1 => (half, half),
      2 => (1.0, 0.0),
      3 => (half, -half),
      4 => (0.0, -1.0),
      5 => (-half, -half),
      6 => (-1.0, 0.0),
      _ => (-half, half),
    };
  }
  let radians = degrees.to_radians();
  (crate::machine::recorded_math("sin", radians).unwrap_or_else(|| radians.sin()), radians.cos())
}

fn parse_transform_list(text: &str) -> Result<Matrix, Throw> {
  let syntax = || Throw::Dom("SyntaxError", format!("Failed to construct 'DOMMatrix': Failed to parse '{text}'."));
  let trimmed = text.trim();
  if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
    return Ok(Matrix::identity());
  }
  let mut result = Matrix::identity();
  let mut rest = trimmed;
  while !rest.is_empty() {
    let open = rest.find('(').ok_or_else(syntax)?;
    let close = rest.find(')').ok_or_else(syntax)?;
    let name = rest[..open].trim().to_ascii_lowercase();
    let numbers: Vec<f64> = rest[open + 1..close]
      .split(|character: char| character == ',' || character.is_whitespace())
      .filter(|part| !part.is_empty())
      .map(|part| parse_number(part, &name))
      .collect::<Option<Vec<_>>>()
      .ok_or_else(syntax)?;
    let step = match (name.as_str(), numbers.len()) {
      ("matrix", 6) => Matrix::from_2d(&[numbers[0], numbers[1], numbers[2], numbers[3], numbers[4], numbers[5]]),
      ("matrix3d", 16) => Matrix { m: numbers.clone().try_into().unwrap(), is_2d: false },
      ("translate", 1 | 2) => Matrix::identity().translated(numbers[0], numbers.get(1).copied().unwrap_or(0.0), 0.0),
      ("translatex", 1) => Matrix::identity().translated(numbers[0], 0.0, 0.0),
      ("translatey", 1) => Matrix::identity().translated(0.0, numbers[0], 0.0),
      ("scale", 1 | 2) => Matrix::identity().scaled(numbers[0], numbers.get(1).copied().unwrap_or(numbers[0]), 1.0, 0.0, 0.0, 0.0),
      ("scalex", 1) => Matrix::identity().scaled(numbers[0], 1.0, 1.0, 0.0, 0.0, 0.0),
      ("scaley", 1) => Matrix::identity().scaled(1.0, numbers[0], 1.0, 0.0, 0.0, 0.0),
      ("rotate", 1) => Matrix::identity().rotated_axis(0.0, 0.0, 1.0, numbers[0]),
      ("skewx", 1) => Matrix::identity().skewed(numbers[0], 0.0),
      ("skewy", 1) => Matrix::identity().skewed(0.0, numbers[0]),
      _ => return Err(syntax()),
    };
    result = result.multiply(&step);
    rest = rest[close + 1..].trim_start();
  }
  Ok(result)
}

fn parse_number(part: &str, function: &str) -> Option<f64> {
  let lower = part.to_ascii_lowercase();
  let angle = |suffix: &str, factor: f64| lower.strip_suffix(suffix).and_then(|value| value.parse::<f64>().ok()).map(|value| value * factor);
  if function.starts_with("rotate") || function.starts_with("skew") {
    return angle("deg", 1.0).or_else(|| angle("grad", 0.9)).or_else(|| angle("rad", 180.0 / std::f64::consts::PI)).or_else(|| angle("turn", 360.0)).or_else(|| (lower == "0").then_some(0.0));
  }
  lower.strip_suffix("px").unwrap_or(&lower).parse().ok()
}

fn from_sequence(values: &[f64], method: &str) -> Result<Matrix, Throw> {
  match values.len() {
    6 => Ok(Matrix::from_2d(&[values[0], values[1], values[2], values[3], values[4], values[5]])),
    16 => Ok(Matrix { m: values.try_into().unwrap(), is_2d: false }),
    _ => Err(Throw::Type(format!("Failed to {method}: The sequence must contain 6 elements for a 2D matrix or 16 elements for a 3D matrix."))),
  }
}

fn init_value<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, iface: &str) -> Result<Matrix, Throw> {
  if value.is_undefined() {
    return Ok(Matrix::identity());
  }
  if value.is_string() {
    let realm = host::realm_of_context(scope);
    if host::with(|host| matches!(host.realms[realm as usize].kind, host::RealmKind::Worker)) {
      return Err(Throw::Type(format!("Failed to construct '{iface}': DOMMatrix can't be constructed with strings on workers.")));
    }
    return parse_transform_list(&value.to_rust_string_lossy(scope));
  }
  let items = sequence_items(scope, value, &format!("Failed to construct '{iface}': The provided value cannot be converted to a sequence."))?;
  let mut numbers = Vec::with_capacity(items.len());
  for item in items {
    numbers.push(item.number_value(scope).ok_or(Throw::Pending)?);
  }
  from_sequence(&numbers, &format!("construct '{iface}'"))
}

fn matrix_init<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, method: &str) -> Result<Matrix, Throw> {
  if value.is_null_or_undefined() {
    return Ok(Matrix::identity());
  }
  if let Some(object) = value.to_object(scope).filter(|_| value.is_object()) {
    if let Some(id) = host::obj_id(scope, object) {
      if let Some(matrix) = host::data_ref::<Matrix, _>(id, |matrix| *matrix) {
        return Ok(matrix);
      }
    }
  }
  if !value.is_object() {
    return Err(Throw::Type(format!("Failed to execute '{method}': The provided value is not of type 'DOMMatrixInit'.")));
  }
  let field = |scope: &mut v8::PinScope<'s, '_>, name: &str| dict_f64(scope, value, name);
  let a = field(scope, "a");
  let b = field(scope, "b");
  let c = field(scope, "c");
  let d = field(scope, "d");
  let e = field(scope, "e");
  let f = field(scope, "f");
  let mut m = IDENTITY;
  let names = ["m11", "m12", "m13", "m14", "m21", "m22", "m23", "m24", "m31", "m32", "m33", "m34", "m41", "m42", "m43", "m44"];
  let mut given = [None; 16];
  for (index, name) in names.iter().enumerate() {
    given[index] = field(scope, name);
  }
  let pairs = [(a, 0), (b, 1), (c, 4), (d, 5), (e, 12), (f, 13)];
  for (short, index) in pairs {
    if let (Some(short), Some(long)) = (short, given[index]) {
      if !(short == long || short.is_nan() && long.is_nan()) {
        return Err(Throw::Type(format!("Failed to execute '{method}': Property mismatch on matrix initialization.")));
      }
    }
    m[index] = given[index].or(short).unwrap_or(m[index]);
  }
  for index in [2, 3, 6, 7, 8, 9, 10, 11, 14, 15] {
    if let Some(value) = given[index] {
      m[index] = value;
    }
  }
  let three_d = [2, 3, 6, 7, 8, 9, 11, 14].iter().any(|index| m[*index] != 0.0) || m[10] != 1.0 || m[15] != 1.0;
  let is_2d = match dict_bool(scope, value, "is2D") {
    Some(true) if three_d => return Err(Throw::Type(format!("Failed to execute '{method}': The is2D member is set to true but the input matrix is a 3D matrix."))),
    Some(flag) => flag,
    None => !three_d,
  };
  Ok(Matrix { m, is_2d })
}

fn wrap<'s>(scope: &mut v8::PinScope<'s, '_>, matrix: Matrix, read_only: bool) -> v8::Local<'s, v8::Object> {
  let realm = host::realm_of_context(scope);
  host::wrap_new(scope, Backing::Data(Box::new(matrix)), realm, if read_only { "DOMMatrixReadOnly" } else { "DOMMatrix" })
}

pub fn dom_matrix_2d<'s>(scope: &mut v8::PinScope<'s, '_>, values: &[f64; 6]) -> v8::Local<'s, v8::Object> {
  wrap(scope, Matrix::from_2d(values), false)
}

fn this_matrix<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<Matrix, Throw> {
  host::this_data::<Matrix, _>(scope, args, |matrix| *matrix)
}

fn store<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, matrix: Matrix) -> Result<(), Throw> {
  host::this_data::<Matrix, _>(scope, args, |current| *current = matrix)
}

fn opt<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32, default: f64) -> Result<f64, Throw> {
  if args.length() > index && !args.get(index).is_undefined() {
    arg_f64(scope, args, index)
  } else {
    Ok(default)
  }
}

fn construct<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, iface: &str) -> Result<(), Throw> {
  let matrix = init_value(scope, args.get(0), iface)?;
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(matrix)));
  Ok(())
}

h!(matrix_constructor(scope, args, rv) {
  construct(scope, args, "DOMMatrix")
});

h!(read_only_constructor(scope, args, rv) {
  construct(scope, args, "DOMMatrixReadOnly")
});

macro_rules! element {
  ($get:ident, $set:ident, $index:expr) => {
    h!($get(scope, args, rv) {
      rv.set_double(this_matrix(scope, args)?.m[$index]);
      Ok(())
    });
    h!($set(scope, args, rv) {
      let value = arg_f64(scope, args, 0)?;
      host::this_data::<Matrix, _>(scope, args, |matrix| {
        matrix.m[$index] = value;
        if !matches!($index, 0 | 1 | 4 | 5 | 12 | 13) && value != if matches!($index, 10 | 15) { 1.0 } else { 0.0 } {
          matrix.is_2d = false;
        }
      })?;
      Ok(())
    });
  };
}

element!(get_m11, set_m11, 0);
element!(get_m12, set_m12, 1);
element!(get_m13, set_m13, 2);
element!(get_m14, set_m14, 3);
element!(get_m21, set_m21, 4);
element!(get_m22, set_m22, 5);
element!(get_m23, set_m23, 6);
element!(get_m24, set_m24, 7);
element!(get_m31, set_m31, 8);
element!(get_m32, set_m32, 9);
element!(get_m33, set_m33, 10);
element!(get_m34, set_m34, 11);
element!(get_m41, set_m41, 12);
element!(get_m42, set_m42, 13);
element!(get_m43, set_m43, 14);
element!(get_m44, set_m44, 15);

h!(get_is_2d(scope, args, rv) {
  rv.set_bool(this_matrix(scope, args)?.is_2d);
  Ok(())
});

h!(get_is_identity(scope, args, rv) {
  rv.set_bool(this_matrix(scope, args)?.is_identity());
  Ok(())
});

fn number_text<'s>(scope: &mut v8::PinScope<'s, '_>, value: f64) -> String {
  let number: v8::Local<v8::Value> = v8::Number::new(scope, value).into();
  number.to_rust_string_lossy(scope)
}

h!(to_string(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  if matrix.m.iter().any(|value| !value.is_finite()) {
    return Err(Throw::Dom("InvalidStateError", "Failed to execute 'toString' on 'DOMMatrixReadOnly': Cannot be serialized with NaN or Infinity values.".into()));
  }
  let (name, values): (&str, Vec<f64>) = if matrix.is_2d { ("matrix", vec![matrix.m[0], matrix.m[1], matrix.m[4], matrix.m[5], matrix.m[12], matrix.m[13]]) } else { ("matrix3d", matrix.m.to_vec()) };
  let parts: Vec<String> = values.into_iter().map(|value| number_text(scope, value)).collect();
  set_str(scope, rv, &format!("{name}({})", parts.join(", ")))
});

h!(to_json(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  let object = v8::Object::new(scope);
  let pairs = [("a", 0), ("b", 1), ("c", 4), ("d", 5), ("e", 12), ("f", 13), ("m11", 0), ("m12", 1), ("m13", 2), ("m14", 3), ("m21", 4), ("m22", 5), ("m23", 6), ("m24", 7), ("m31", 8), ("m32", 9), ("m33", 10), ("m34", 11), ("m41", 12), ("m42", 13), ("m43", 14), ("m44", 15)];
  for (name, index) in pairs {
    let value = v8::Number::new(scope, matrix.m[index]).into();
    set_prop(scope, object, name, value);
  }
  let is_2d = v8::Boolean::new(scope, matrix.is_2d).into();
  set_prop(scope, object, "is2D", is_2d);
  let is_identity = v8::Boolean::new(scope, matrix.is_identity()).into();
  set_prop(scope, object, "isIdentity", is_identity);
  rv.set(object.into());
  Ok(())
});

h!(to_float32_array(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  let bytes: Vec<u8> = matrix.m.iter().flat_map(|value| (*value as f32).to_le_bytes()).collect();
  let buffer = crate::impls::frames::new_array_buffer(scope, &bytes);
  rv.set(v8::Float32Array::new(scope, buffer, 0, 16).ok_or(Throw::Pending)?.into());
  Ok(())
});

h!(to_float64_array(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  let bytes: Vec<u8> = matrix.m.iter().flat_map(|value| value.to_le_bytes()).collect();
  let buffer = crate::impls::frames::new_array_buffer(scope, &bytes);
  rv.set(v8::Float64Array::new(scope, buffer, 0, 16).ok_or(Throw::Pending)?.into());
  Ok(())
});

fn transform<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, method: &str) -> Result<Matrix, Throw> {
  let matrix = this_matrix(scope, args)?;
  Ok(match method {
    "translate" => matrix.translated(opt(scope, args, 0, 0.0)?, opt(scope, args, 1, 0.0)?, opt(scope, args, 2, 0.0)?),
    "scale" => {
      let sx = opt(scope, args, 0, 1.0)?;
      let sy = opt(scope, args, 1, sx)?;
      matrix.scaled(sx, sy, opt(scope, args, 2, 1.0)?, opt(scope, args, 3, 0.0)?, opt(scope, args, 4, 0.0)?, opt(scope, args, 5, 0.0)?)
    }
    "scale3d" => {
      let scale = opt(scope, args, 0, 1.0)?;
      matrix.scaled(scale, scale, scale, opt(scope, args, 1, 0.0)?, opt(scope, args, 2, 0.0)?, opt(scope, args, 3, 0.0)?)
    }
    "rotate" => {
      let first = opt(scope, args, 0, 0.0)?;
      if args.length() < 2 || args.get(1).is_undefined() && args.get(2).is_undefined() {
        matrix.rotated_axis(0.0, 0.0, 1.0, first)
      } else {
        let y = opt(scope, args, 1, 0.0)?;
        let z = opt(scope, args, 2, 0.0)?;
        matrix.rotated_axis(0.0, 0.0, 1.0, z).rotated_axis(0.0, 1.0, 0.0, y).rotated_axis(1.0, 0.0, 0.0, first)
      }
    }
    "rotateAxisAngle" => matrix.rotated_axis(opt(scope, args, 0, 0.0)?, opt(scope, args, 1, 0.0)?, opt(scope, args, 2, 0.0)?, opt(scope, args, 3, 0.0)?),
    "rotateFromVector" => {
      let x = opt(scope, args, 0, 0.0)?;
      let y = opt(scope, args, 1, 0.0)?;
      matrix.rotated_axis(0.0, 0.0, 1.0, if x == 0.0 && y == 0.0 { 0.0 } else { y.atan2(x).to_degrees() })
    }
    "skewX" => matrix.skewed(opt(scope, args, 0, 0.0)?, 0.0),
    "skewY" => matrix.skewed(0.0, opt(scope, args, 0, 0.0)?),
    "flipX" => matrix.multiply(&Matrix::from_2d(&[-1.0, 0.0, 0.0, 1.0, 0.0, 0.0])),
    "flipY" => matrix.multiply(&Matrix::from_2d(&[1.0, 0.0, 0.0, -1.0, 0.0, 0.0])),
    "inverse" => matrix.inverse(),
    "multiply" => {
      let other = matrix_init(scope, args.get(0), "multiply' on 'DOMMatrixReadOnly")?;
      matrix.multiply(&other)
    }
    "preMultiply" => {
      let other = matrix_init(scope, args.get(0), "preMultiplySelf' on 'DOMMatrix")?;
      other.multiply(&matrix)
    }
    _ => matrix,
  })
}

macro_rules! returning {
  ($name:ident, $method:expr) => {
    h!($name(scope, args, rv) {
      let result = transform(scope, args, $method)?;
      rv.set(wrap(scope, result, false).into());
      Ok(())
    });
  };
}

macro_rules! mutating {
  ($name:ident, $method:expr) => {
    h!($name(scope, args, rv) {
      let result = transform(scope, args, $method)?;
      store(scope, args, result)?;
      rv.set(args.this().into());
      Ok(())
    });
  };
}

returning!(translate, "translate");
returning!(scale, "scale");
returning!(scale3d, "scale3d");
returning!(rotate, "rotate");
returning!(rotate_axis_angle, "rotateAxisAngle");
returning!(rotate_from_vector, "rotateFromVector");
returning!(skew_x, "skewX");
returning!(skew_y, "skewY");
returning!(flip_x, "flipX");
returning!(flip_y, "flipY");
returning!(inverse, "inverse");
returning!(multiply, "multiply");
mutating!(translate_self, "translate");
mutating!(scale_self, "scale");
mutating!(scale3d_self, "scale3d");
mutating!(rotate_self, "rotate");
mutating!(rotate_axis_angle_self, "rotateAxisAngle");
mutating!(rotate_from_vector_self, "rotateFromVector");
mutating!(skew_x_self, "skewX");
mutating!(skew_y_self, "skewY");
mutating!(invert_self, "inverse");
mutating!(multiply_self, "multiply");
mutating!(pre_multiply_self, "preMultiply");

h!(scale_non_uniform(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  let result = matrix.scaled(opt(scope, args, 0, 1.0)?, opt(scope, args, 1, 1.0)?, 1.0, 0.0, 0.0, 0.0);
  rv.set(wrap(scope, result, false).into());
  Ok(())
});

h!(set_matrix_value(scope, args, rv) {
  let text = arg_string(scope, args, 0)?;
  let matrix = parse_transform_list(&text).map_err(|_| Throw::Dom("SyntaxError", format!("Failed to execute 'setMatrixValue' on 'DOMMatrix': Failed to parse '{text}'.")))?;
  store(scope, args, matrix)?;
  rv.set(args.this().into());
  Ok(())
});

h!(transform_point(scope, args, rv) {
  let matrix = this_matrix(scope, args)?;
  let point = args.get(0);
  let x = dict_f64(scope, point, "x").unwrap_or(0.0);
  let y = dict_f64(scope, point, "y").unwrap_or(0.0);
  let z = dict_f64(scope, point, "z").unwrap_or(0.0);
  let w = dict_f64(scope, point, "w").unwrap_or(1.0);
  let m = &matrix.m;
  let out = [m[0] * x + m[4] * y + m[8] * z + m[12] * w, m[1] * x + m[5] * y + m[9] * z + m[13] * w, m[2] * x + m[6] * y + m[10] * z + m[14] * w, m[3] * x + m[7] * y + m[11] * z + m[15] * w];
  rv.set(wrap_point(scope, Point(out), false).into());
  Ok(())
});

#[derive(Clone, Copy)]
pub struct Point(pub [f64; 4]);

fn wrap_point<'s>(scope: &mut v8::PinScope<'s, '_>, point: Point, read_only: bool) -> v8::Local<'s, v8::Object> {
  let realm = host::realm_of_context(scope);
  host::wrap_new(scope, Backing::Data(Box::new(point)), realm, if read_only { "DOMPointReadOnly" } else { "DOMPoint" })
}

fn this_point<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>) -> Result<Point, Throw> {
  host::this_data::<Point, _>(scope, args, |point| *point)
}

h!(point_constructor(scope, args, rv) {
  let point = Point([opt(scope, args, 0, 0.0)?, opt(scope, args, 1, 0.0)?, opt(scope, args, 2, 0.0)?, opt(scope, args, 3, 1.0)?]);
  host::adopt_this(scope, args.this(), Backing::Data(Box::new(point)));
  Ok(())
});

fn point_init<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> Point {
  Point([dict_f64(scope, value, "x").unwrap_or(0.0), dict_f64(scope, value, "y").unwrap_or(0.0), dict_f64(scope, value, "z").unwrap_or(0.0), dict_f64(scope, value, "w").unwrap_or(1.0)])
}

h!(point_from_point(scope, args, rv) {
  let point = point_init(scope, args.get(0));
  rv.set(wrap_point(scope, point, false).into());
  Ok(())
});

h!(point_read_only_from_point(scope, args, rv) {
  let point = point_init(scope, args.get(0));
  rv.set(wrap_point(scope, point, true).into());
  Ok(())
});

macro_rules! coordinate {
  ($get:ident, $set:ident, $index:expr) => {
    h!($get(scope, args, rv) {
      rv.set_double(this_point(scope, args)?.0[$index]);
      Ok(())
    });
    h!($set(scope, args, rv) {
      let value = arg_f64(scope, args, 0)?;
      host::this_data::<Point, _>(scope, args, |point| point.0[$index] = value)?;
      Ok(())
    });
  };
}

coordinate!(point_x, set_point_x, 0);
coordinate!(point_y, set_point_y, 1);
coordinate!(point_z, set_point_z, 2);
coordinate!(point_w, set_point_w, 3);

h!(point_to_json(scope, args, rv) {
  let point = this_point(scope, args)?;
  let object = v8::Object::new(scope);
  for (name, value) in ["x", "y", "z", "w"].iter().zip(point.0) {
    let number = v8::Number::new(scope, value).into();
    set_prop(scope, object, name, number);
  }
  rv.set(object.into());
  Ok(())
});

h!(point_matrix_transform(scope, args, rv) {
  let Point([x, y, z, w]) = this_point(scope, args)?;
  let matrix = matrix_init(scope, args.get(0), "matrixTransform' on 'DOMPointReadOnly")?;
  let m = &matrix.m;
  let out = [m[0] * x + m[4] * y + m[8] * z + m[12] * w, m[1] * x + m[5] * y + m[9] * z + m[13] * w, m[2] * x + m[6] * y + m[10] * z + m[14] * w, m[3] * x + m[7] * y + m[11] * z + m[15] * w];
  rv.set(wrap_point(scope, Point(out), false).into());
  Ok(())
});

fn static_from<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, read_only: bool, kind: &str) -> Result<Matrix, Throw> {
  let iface = if read_only { "DOMMatrixReadOnly" } else { "DOMMatrix" };
  match kind {
    "matrix" => matrix_init(scope, args.get(0), &format!("fromMatrix' on '{iface}")),
    _ => {
      let value = args.get(0);
      let method = format!("{kind}' on '{iface}");
      let valid = if kind == "fromFloat32Array" { value.is_float32_array() } else { value.is_float64_array() };
      if !valid {
        let expected = if kind == "fromFloat32Array" { "Float32Array" } else { "Float64Array" };
        return Err(Throw::Type(format!("Failed to execute '{method}': parameter 1 is not of type '{expected}'.")));
      }
      let view = v8::Local::<v8::ArrayBufferView>::try_from(value).map_err(|_| Throw::Pending)?;
      let mut bytes = vec![0u8; view.byte_length()];
      view.copy_contents(&mut bytes);
      let numbers: Vec<f64> = if kind == "fromFloat32Array" { bytes.chunks_exact(4).map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()) as f64).collect() } else { bytes.chunks_exact(8).map(|chunk| f64::from_le_bytes(chunk.try_into().unwrap())).collect() };
      from_sequence(&numbers, &format!("execute '{method}'"))
    }
  }
}

macro_rules! static_constructor {
  ($name:ident, $read_only:expr, $kind:expr) => {
    h!($name(scope, args, rv) {
      let matrix = static_from(scope, args, $read_only, $kind)?;
      rv.set(wrap(scope, matrix, $read_only).into());
      Ok(())
    });
  };
}

static_constructor!(from_matrix, false, "matrix");
static_constructor!(from_float32, false, "fromFloat32Array");
static_constructor!(from_float64, false, "fromFloat64Array");
static_constructor!(read_only_from_matrix, true, "matrix");
static_constructor!(read_only_from_float32, true, "fromFloat32Array");
static_constructor!(read_only_from_float64, true, "fromFloat64Array");

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  let mut out: Vec<Entry> = vec![
    ("DOMMatrixReadOnly", "constructor", Construct, read_only_constructor),
    ("DOMMatrix", "constructor", Construct, matrix_constructor),
    ("DOMMatrixReadOnly", "fromMatrix", StaticMethod, read_only_from_matrix),
    ("DOMMatrixReadOnly", "fromFloat32Array", StaticMethod, read_only_from_float32),
    ("DOMMatrixReadOnly", "fromFloat64Array", StaticMethod, read_only_from_float64),
    ("DOMMatrix", "fromMatrix", StaticMethod, from_matrix),
    ("DOMMatrix", "fromFloat32Array", StaticMethod, from_float32),
    ("DOMMatrix", "fromFloat64Array", StaticMethod, from_float64),
    ("DOMMatrixReadOnly", "is2D", Get, get_is_2d),
    ("DOMMatrixReadOnly", "isIdentity", Get, get_is_identity),
    ("DOMMatrixReadOnly", "toString", Method, to_string),
    ("DOMMatrixReadOnly", "toJSON", Method, to_json),
    ("DOMMatrixReadOnly", "toFloat32Array", Method, to_float32_array),
    ("DOMMatrixReadOnly", "toFloat64Array", Method, to_float64_array),
    ("DOMMatrixReadOnly", "transformPoint", Method, transform_point),
    ("DOMMatrixReadOnly", "translate", Method, translate),
    ("DOMMatrixReadOnly", "scale", Method, scale),
    ("DOMMatrixReadOnly", "scaleNonUniform", Method, scale_non_uniform),
    ("DOMMatrixReadOnly", "scale3d", Method, scale3d),
    ("DOMMatrixReadOnly", "rotate", Method, rotate),
    ("DOMMatrixReadOnly", "rotateFromVector", Method, rotate_from_vector),
    ("DOMMatrixReadOnly", "rotateAxisAngle", Method, rotate_axis_angle),
    ("DOMMatrixReadOnly", "skewX", Method, skew_x),
    ("DOMMatrixReadOnly", "skewY", Method, skew_y),
    ("DOMMatrixReadOnly", "multiply", Method, multiply),
    ("DOMMatrixReadOnly", "flipX", Method, flip_x),
    ("DOMMatrixReadOnly", "flipY", Method, flip_y),
    ("DOMMatrixReadOnly", "inverse", Method, inverse),
    ("DOMMatrix", "multiplySelf", Method, multiply_self),
    ("DOMMatrix", "preMultiplySelf", Method, pre_multiply_self),
    ("DOMMatrix", "translateSelf", Method, translate_self),
    ("DOMMatrix", "scaleSelf", Method, scale_self),
    ("DOMMatrix", "scale3dSelf", Method, scale3d_self),
    ("DOMMatrix", "rotateSelf", Method, rotate_self),
    ("DOMMatrix", "rotateFromVectorSelf", Method, rotate_from_vector_self),
    ("DOMMatrix", "rotateAxisAngleSelf", Method, rotate_axis_angle_self),
    ("DOMMatrix", "skewXSelf", Method, skew_x_self),
    ("DOMMatrix", "skewYSelf", Method, skew_y_self),
    ("DOMMatrix", "invertSelf", Method, invert_self),
    ("DOMMatrix", "setMatrixValue", Method, set_matrix_value),
  ];
  out.extend([
    ("DOMPointReadOnly", "constructor", Construct, point_constructor as crate::bindings::Handler),
    ("DOMPoint", "constructor", Construct, point_constructor),
    ("DOMPointReadOnly", "fromPoint", StaticMethod, point_read_only_from_point),
    ("DOMPoint", "fromPoint", StaticMethod, point_from_point),
    ("DOMPointReadOnly", "toJSON", Method, point_to_json),
    ("DOMPointReadOnly", "matrixTransform", Method, point_matrix_transform),
  ]);
  for (name, getter, setter) in [("x", point_x as crate::bindings::Handler, set_point_x as crate::bindings::Handler), ("y", point_y, set_point_y), ("z", point_z, set_point_z), ("w", point_w, set_point_w)] {
    out.push(("DOMPointReadOnly", name, Get, getter));
    out.push(("DOMPoint", name, Get, getter));
    out.push(("DOMPoint", name, Set, setter));
  }
  let elements: [(&str, &str, crate::bindings::Handler, crate::bindings::Handler); 22] = [
    ("a", "a", get_m11, set_m11),
    ("b", "b", get_m12, set_m12),
    ("c", "c", get_m21, set_m21),
    ("d", "d", get_m22, set_m22),
    ("e", "e", get_m41, set_m41),
    ("f", "f", get_m42, set_m42),
    ("m11", "m11", get_m11, set_m11),
    ("m12", "m12", get_m12, set_m12),
    ("m13", "m13", get_m13, set_m13),
    ("m14", "m14", get_m14, set_m14),
    ("m21", "m21", get_m21, set_m21),
    ("m22", "m22", get_m22, set_m22),
    ("m23", "m23", get_m23, set_m23),
    ("m24", "m24", get_m24, set_m24),
    ("m31", "m31", get_m31, set_m31),
    ("m32", "m32", get_m32, set_m32),
    ("m33", "m33", get_m33, set_m33),
    ("m34", "m34", get_m34, set_m34),
    ("m41", "m41", get_m41, set_m41),
    ("m42", "m42", get_m42, set_m42),
    ("m43", "m43", get_m43, set_m43),
    ("m44", "m44", get_m44, set_m44),
  ];
  for (name, _, getter, setter) in elements {
    out.push(("DOMMatrixReadOnly", name, Get, getter));
    out.push(("DOMMatrix", name, Get, getter));
    out.push(("DOMMatrix", name, Set, setter));
  }
  out
}
