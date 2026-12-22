import Foundation

/// A text of the app in the language of the user, by the name it has in
/// `android/app/src/main/res/values/strings.xml` (see `make-strings.py`),
/// with `values` put where it asks for them: a `String` for `%1$@`, an
/// `Int` for `%1$ld`.
func L(_ name: String, _ values: CVarArg...) -> String {
    let text = Bundle.module.localizedString(forKey: name, value: nil, table: nil)
    return values.isEmpty ? text : String(format: text, locale: Locale.current, arguments: values)
}

/// A text that depends on a number (`plurals` in the Android app), with the
/// number put in it.
func LP(_ name: String, _ count: Int) -> String {
    let form = count == 1 ? "one" : "other"
    let text = Bundle.module.localizedString(forKey: "\(name).\(form)", value: nil, table: nil)
    return String(format: text, locale: Locale.current, arguments: [count])
}

/// What to tell the user when `error` came from the core.
func said(_ error: Error) -> String {
    switch error {
    case let error as BridgeError:
        switch error {
        case .Unauthorized(let message), .WrongPin(let message), .NotFound(let message),
             .Network(let message), .NotConnected(let message), .Failed(let message),
             .Stopped(let message):
            return message
        }
    default:
        return error.localizedDescription
    }
}
