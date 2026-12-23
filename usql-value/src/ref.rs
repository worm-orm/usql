use super::Type;
use crate::{JsonValue, Value};
use alloc::boxed::Box;
use bytes::Bytes;
use core::fmt;
use geob::types::{GeoType, GeobRef, GeometryRef};
use ordered_float::OrderedFloat;

macro_rules! impl_is {
    ($($name: ident => $variant: ident),+) => {
        $(
            pub fn $name(&self) -> bool {
                matches!(self, Self::$variant(_))
            }
        )*
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ValueRef<'a> {
    Null,
    Bool(bool),
    SmallInt(i16),
    Int(i32),
    BigInt(i64),
    Float(OrderedFloat<f32>),
    Double(OrderedFloat<f64>),
    Text(&'a str),
    ByteArray(&'a [u8]),
    Date(chrono::NaiveDate),
    Time(chrono::NaiveTime),
    Timestamp(chrono::NaiveDateTime),
    Uuid(uuid::Uuid),
    Json(&'a JsonValue),
    Array(&'a [Value]),
    Geometry(GeobRef<'a>),
    Vector(&'a [f32]),
}

impl ValueRef<'_> {
    pub fn get_type(&self) -> Option<Type> {
        match self {
            Self::Null => None,
            Self::Bool(_) => Some(Type::Bool),
            Self::SmallInt(_) => Some(Type::SmallInt),
            Self::Int(_) => Some(Type::SmallInt),
            Self::BigInt(_) => Some(Type::BigInt),
            Self::Float(_) => Some(Type::Float),
            Self::Double(_) => Some(Type::Double),
            Self::Text(_) => Some(Type::Text),
            Self::ByteArray(_) => Some(Type::Blob),
            Self::Date(_) => Some(Type::Date),
            Self::Time(_) => Some(Type::Time),
            Self::Timestamp(_) => Some(Type::DateTime),
            Self::Uuid(_) => Some(Type::Uuid),
            Self::Json(_) => Some(Type::Json),
            Self::Array(values) => {
                if let Some(first) = values.first() {
                    Some(Type::Array(Box::new(first.get_type()?)))
                } else {
                    None
                }
            }
            Self::Geometry(geo) => match geo.geometry() {
                GeometryRef::Point(_) => Some(Type::Geometry(GeoType::Point)),
                GeometryRef::LineString(_) => Some(Type::Geometry(GeoType::LineString)),
                GeometryRef::Polygon(_) => Some(Type::Geometry(GeoType::Polygon)),
                GeometryRef::MultiPoint(_) => Some(Type::Geometry(GeoType::MultiPoint)),
                GeometryRef::MultiLineString(_) => Some(Type::Geometry(GeoType::MultiLineString)),
                GeometryRef::MultiPolygon(_) => Some(Type::Geometry(GeoType::MultiPolygon)),
                GeometryRef::Collection(_) => Some(Type::Geometry(GeoType::Collection)),
            },
            Self::Vector(_) => Some(Type::Vector),
        }
    }

    impl_is!(
        is_bool => Bool,
        is_smallint => SmallInt,
        is_int => Int,
        is_bigint => BigInt,
        is_float => Float,
        is_double => Double,
        is_text => Text,
        is_binary => ByteArray,
        is_date => Date,
        is_datetime => Timestamp,
        is_time => Time,
        is_uuid => Uuid,
        is_json => Json,
        is_array => Array,
        is_geometry => Geometry,
        is_vector => Vector
    );

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
}

impl<'a> From<&'a Value> for ValueRef<'a> {
    fn from(value: &'a Value) -> Self {
        match value {
            Value::Null => ValueRef::Null,
            Value::Bool(b) => ValueRef::Bool(*b),
            Value::SmallInt(i) => ValueRef::SmallInt(*i),
            Value::Int(i) => ValueRef::Int(*i),
            Value::BigInt(i) => ValueRef::BigInt(*i),
            Value::Float(f) => ValueRef::Float(*f),
            Value::Double(d) => ValueRef::Double(*d),
            Value::Text(s) => ValueRef::Text(s),
            Value::ByteArray(b) => ValueRef::ByteArray(b),
            Value::Date(d) => ValueRef::Date(*d),
            Value::Time(t) => ValueRef::Time(*t),
            Value::Timestamp(ts) => ValueRef::Timestamp(*ts),
            Value::Uuid(u) => ValueRef::Uuid(*u),
            Value::Json(j) => ValueRef::Json(j),
            Value::Array(arr) => ValueRef::Array(arr),
            Value::Geometry(geo) => ValueRef::Geometry(geo.as_ref()),
            Value::Vector(v) => ValueRef::Vector(v),
        }
    }
}

impl<'a> From<ValueRef<'a>> for Value {
    fn from(value_ref: ValueRef<'a>) -> Self {
        match value_ref {
            ValueRef::Null => Value::Null,
            ValueRef::Bool(b) => Value::Bool(b),
            ValueRef::SmallInt(i) => Value::SmallInt(i),
            ValueRef::Int(i) => Value::Int(i),
            ValueRef::BigInt(i) => Value::BigInt(i),
            ValueRef::Float(f) => Value::Float(f),
            ValueRef::Double(d) => Value::Double(d),
            ValueRef::Text(s) => Value::Text(s.into()),
            ValueRef::ByteArray(b) => Value::ByteArray(Bytes::copy_from_slice(b)),
            ValueRef::Date(d) => Value::Date(d),
            ValueRef::Time(t) => Value::Time(t),
            ValueRef::Timestamp(ts) => Value::Timestamp(ts),
            ValueRef::Uuid(u) => Value::Uuid(u),
            ValueRef::Json(j) => Value::Json(j.clone()),
            ValueRef::Array(arr) => Value::Array(arr.to_vec()),
            ValueRef::Geometry(geo) => Value::Geometry(geo.to_owned()),
            ValueRef::Vector(v) => Value::Vector(v.to_vec()),
        }
    }
}

impl fmt::Display for ValueRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueRef::Null => write!(f, "null"),
            ValueRef::Bool(b) => write!(f, "{}", b),
            ValueRef::SmallInt(i) => write!(f, "{}", i),
            ValueRef::Int(i) => write!(f, "{}", i),
            ValueRef::BigInt(i) => write!(f, "{}", i),
            ValueRef::Float(flt) => write!(f, "{}", flt),
            ValueRef::Double(dbl) => write!(f, "{}", dbl),
            ValueRef::Text(s) => write!(f, "'{}'", s.replace('\'', "''")),
            ValueRef::ByteArray(b) => write!(f, "{:?}", b),
            ValueRef::Date(d) => write!(f, "{}", d),
            ValueRef::Time(t) => write!(f, "{}", t),
            ValueRef::Timestamp(ts) => write!(f, "{}", ts),
            ValueRef::Uuid(u) => write!(f, "{}", u),
            ValueRef::Json(j) => write!(f, "{}", j),
            ValueRef::Geometry(geo) => {
                write!(f, "{}", geo)?;
                Ok(())
            }
            ValueRef::Array(arr) => {
                write!(f, "[")?;
                for (i, value) in arr.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", ValueRef::from(value))?;
                }
                write!(f, "]")
            }
            ValueRef::Vector(items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, "]")
            }
        }
    }
}
