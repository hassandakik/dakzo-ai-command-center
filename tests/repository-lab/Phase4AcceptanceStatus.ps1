function Get-Phase4AcceptanceStatus(
    [bool]$RanLiveSelfDevelopment,
    [bool]$FocusedLiveSelfDevelopment,
    [bool]$SkippedInstaller
) {
    if ($SkippedInstaller) {
        return 'PHASE4_PARTIAL_CHECKS_PASSED'
    }
    if ($FocusedLiveSelfDevelopment) {
        return 'PHASE4_FOCUSED_LIVE_SELF_DEVELOPMENT_PASSED'
    }
    if ($RanLiveSelfDevelopment) {
        return 'PHASE4_ACCEPTANCE_PASSED'
    }
    return 'PHASE4_NON_LIVE_CHECKS_PASSED'
}

function Assert-Phase4AcceptanceStatusContract {
    $cases = @(
        @($false,$false,$false,'PHASE4_NON_LIVE_CHECKS_PASSED'),
        @($false,$false,$true,'PHASE4_PARTIAL_CHECKS_PASSED'),
        @($false,$true,$false,'PHASE4_FOCUSED_LIVE_SELF_DEVELOPMENT_PASSED'),
        @($false,$true,$true,'PHASE4_PARTIAL_CHECKS_PASSED'),
        @($true,$true,$false,'PHASE4_FOCUSED_LIVE_SELF_DEVELOPMENT_PASSED'),
        @($true,$true,$true,'PHASE4_PARTIAL_CHECKS_PASSED'),
        @($true,$false,$true,'PHASE4_PARTIAL_CHECKS_PASSED'),
        @($true,$false,$false,'PHASE4_ACCEPTANCE_PASSED')
    )
    foreach ($case in $cases) {
        $actual = Get-Phase4AcceptanceStatus $case[0] $case[1] $case[2]
        if ($actual -cne $case[3]) {
            throw "Phase 4 acceptance status mismatch: expected $($case[3]), observed $actual."
        }
    }
}
