pub(crate) const TYPE_INFO: &str = "TypeInfo";
pub(crate) const CONTRACT_INFO: &str = "ContractInfo";
pub(crate) const EXTENSION_INFO: &str = "ExtensionInfo";
pub(crate) const FIELD_INFO: &str = "FieldInfo";
pub(crate) const METHOD_INFO: &str = "MethodInfo";

pub(crate) fn is_descriptor(name: &str) -> bool {
    matches!(
        name,
        TYPE_INFO | CONTRACT_INFO | EXTENSION_INFO | FIELD_INFO | METHOD_INFO
    )
}
