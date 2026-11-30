#pragma once
#include <string_view>
namespace phase10f {
// No raw command, executable, argument vector, path or permission is produced
// from repository/model text. This policy only authorizes the synthetic lab.
enum class Origin { owner, repository, model, unknown };
enum class Action { denied, qualify_fixture };
constexpr Action authorize(Origin source, bool confirmed, std::wstring_view action) {
    return source == Origin::owner && confirmed && action == L"--qualify"
        ? Action::qualify_fixture : Action::denied;
}
constexpr bool hex_nonce(std::wstring_view s) {
    if (s.size() != 32) return false;
    for (auto c : s) if (!((c >= L'0' && c <= L'9') || (c >= L'a' && c <= L'f'))) return false;
    return true;
}
constexpr bool local_endpoint(std::wstring_view transport, std::wstring_view address, std::wstring_view port) {
    if (transport != L"tcp" && transport != L"udp") return false;
    if (address != L"127.0.0.1" && address != L"::1") return false;
    if (port.empty() || port.size() > 5) return false;
    unsigned n = 0;
    for (auto c : port) { if (c < L'0' || c > L'9') return false; n = n * 10 + static_cast<unsigned>(c - L'0'); }
    return n > 0 && n <= 65535;
}
constexpr bool restricted_mode(std::wstring_view s) {
    return s == L"count" || s == L"hold" || s == L"memory" || s == L"cpu" ||
        s == L"tree-parent" || s == L"tree-leaf" || s == L"cap-denied" || s == L"breakaway-denied";
}
}
