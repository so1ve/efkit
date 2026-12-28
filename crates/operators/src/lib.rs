#[rustfmt::skip]
mod id_gen;

pub use self::id_gen::OperatorId;

#[cfg(test)]
mod tests {
    use super::OperatorId;

    #[test]
    fn operator_id_round_trips_canonically() {
        assert_eq!(OperatorId::ALL.len(), OperatorId::COUNT);
        for (idx, &op) in OperatorId::ALL.iter().enumerate() {
            assert_eq!(op as usize, idx);
            assert_eq!(OperatorId::from_id_or_alias(op.as_char_id()), Some(op));
            assert_eq!(OperatorId::from_id_or_alias(op.as_slug()), Some(op));
            assert_eq!(op.to_string(), op.as_char_id());
        }
        assert_eq!(
            OperatorId::from_id_or_alias("chr_0002_endminm"),
            Some(OperatorId::Endministrator)
        );
        assert_eq!(OperatorId::from_id_or_alias("not_an_operator"), None);
    }
}
