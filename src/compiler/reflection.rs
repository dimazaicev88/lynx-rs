/// Имя дескриптора отражения типа в сгенерированном коде.
pub(crate) const TYPE_INFO: &str = "TypeInfo";

/// Имя дескриптора отражения контракта в сгенерированном коде.
pub(crate) const CONTRACT_INFO: &str = "ContractInfo";

/// Имя дескриптора отражения расширения в сгенерированном коде.
pub(crate) const EXTENSION_INFO: &str = "ExtensionInfo";

/// Имя дескриптора отражения поля в сгенерированном коде.
pub(crate) const FIELD_INFO: &str = "FieldInfo";

/// Имя дескриптора отражения метода в сгенерированном коде.
pub(crate) const METHOD_INFO: &str = "MethodInfo";

/// Возвращает `true`, если имя обозначает дескриптор отражения (TypeInfo, ContractInfo и т.д.).
pub(crate) fn is_descriptor(name: &str) -> bool {
    matches!(
        name,
        TYPE_INFO | CONTRACT_INFO | EXTENSION_INFO | FIELD_INFO | METHOD_INFO
    )
}
