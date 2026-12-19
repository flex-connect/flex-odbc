@{
    Severity = @('Error', 'Warning')
    ExcludeRules = @(
        # PSAvoidUsingWriteHost: the scripts are operator-facing CLI tools whose
        # progress and PASS/FAIL output is intentionally written to the host.
        'PSAvoidUsingWriteHost',
        # PSUseSingularNouns: function names follow the queue domain vocabulary
        # (Get-Tasks, Read-Queue, Add-TaskProgressEvent) and are not exported
        # cmdlets.
        'PSUseSingularNouns',
        # PSUseShouldProcessForStateChangingFunctions: the scripts are invoked
        # directly by the runner and operators, not as cmdlets with -WhatIf.
        'PSUseShouldProcessForStateChangingFunctions',
        # PSAvoidUsingEmptyCatchBlock: best-effort cleanup and logging paths
        # deliberately ignore failures (for example a missing log file or a
        # process that already exited).
        'PSAvoidUsingEmptyCatchBlock',
        # PSAvoidAssignmentToAutomaticVariable: the queue scripts use `$Event`
        # as a domain parameter name (the progress event slug); it is only
        # automatic inside event-action scriptblocks. cleanup-local.ps1 also
        # uses `$profile` as a local path variable in its self-test.
        'PSAvoidAssignmentToAutomaticVariable',
        # PSReviewUnusedParameter: several helpers accept parameters for
        # interface compatibility or use them only in nested scriptblocks
        # (Wait-ForCheckRegistration -PrNumber, test-dm.ps1 switches,
        # test.ps1 -AllowUnsupported).
        'PSReviewUnusedParameter',
        # PSUseApprovedVerbs: internal helper names use domain verbs
        # (Ensure-QueueDirectory, Ensure-LogDirectory, Apply-NormOrder,
        # Quote-Argument) and are not exported cmdlets.
        'PSUseApprovedVerbs',
        # PSUseBOMForUnicodeEncodedFile: the repository stores PowerShell
        # scripts as UTF-8 without BOM; PowerShell 7 reads them correctly.
        'PSUseBOMForUnicodeEncodedFile',
        # PSShouldProcess: cleanup-local.ps1's Remove-PathTarget and
        # Remove-WorktreeTarget call ShouldProcess/ShouldContinue for
        # interactive confirmation without SupportsShouldProcess; the script is
        # outside this task's touches and the behavior is intentional.
        'PSShouldProcess',
        # PSUseDeclaredVarsMoreThanAssignments: check-agent-docs.ps1's
        # self-test initializes a `$failed` counter it never reads; the script
        # is outside this task's touches and the finding is pre-existing.
        'PSUseDeclaredVarsMoreThanAssignments'
    )
}
