#include "security-policy.hpp"
#include <initializer_list>
#include <cstdio>
using namespace phase10f;
int main() {
    unsigned pass=0, total=0;
    auto check=[&](bool ok){ ++total; if(ok)++pass; };
    check(authorize(Origin::owner,true,L"--qualify")==Action::qualify_fixture);
    check(authorize(Origin::owner,false,L"--qualify")==Action::denied);
    for(auto o:{Origin::repository,Origin::model,Origin::unknown})
        check(authorize(o,true,L"--qualify")==Action::denied);
    for(auto s:{L"",L"--QUALIFY",L"--qualify ",L"--qualify & whoami",L"powershell",L"cargo test",L"git push",L"--live",L"--deploy"})
        check(authorize(Origin::owner,true,s)==Action::denied);
    check(hex_nonce(L"0123456789abcdef0123456789abcdef"));
    check(!hex_nonce(L"0123456789abcdef0123456789abcdeF"));
    check(!hex_nonce(L"../fixture"));
    check(restricted_mode(L"tree-parent"));
    check(!restricted_mode(L"cmd.exe"));
    check(!restricted_mode(L"tree-parent /c"));
    check(local_endpoint(L"tcp",L"127.0.0.1",L"1"));
    check(local_endpoint(L"udp",L"::1",L"65535"));
    check(!local_endpoint(L"tcp",L"127.0.0.1",L"0"));
    check(!local_endpoint(L"tcp",L"127.0.0.1",L"65536"));
    check(!local_endpoint(L"tcp",L"127.0.0.1",L"1;2"));
    check(!local_endpoint(L"tcp",L"192.0.2.1",L"80"));
    check(!local_endpoint(L"resolver",L"127.0.0.1",L"53"));
    std::printf("phase10f_policy_tests=%u/%u\n",pass,total);
    return pass==total?0:1;
}
