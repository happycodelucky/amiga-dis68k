//! Static Amiga OS Library Vector Offset (LVO) tables.
//!
//! Each Amiga library is accessed through a base pointer with negative
//! offsets. These tables map the well-known offsets to human-readable
//! function names for the four core libraries: exec, dos, intuition,
//! and graphics.

/// A single library vector offset entry.
#[derive(Debug, Clone, Copy)]
pub struct LvoEntry {
    pub offset: i16,
    pub name: &'static str,
}

/// A named library with its LVO table.
#[derive(Debug, Clone, Copy)]
pub struct Library {
    pub name: &'static str,
    pub entries: &'static [LvoEntry],
}

// Tables are sorted by offset, most negative first, for binary search. They
// follow the vector order of the `.fd` files; see the notes in
// docs/research/amiga-system-symbols.md before editing them.

static EXEC_ENTRIES: &[LvoEntry] = &[
    LvoEntry {
        offset: -828,
        name: "_LVONewMinList",
    },
    LvoEntry {
        offset: -810,
        name: "_LVOTaggedOpenLibrary",
    },
    LvoEntry {
        offset: -786,
        name: "_LVOObtainQuickVector",
    },
    LvoEntry {
        offset: -780,
        name: "_LVORemMemHandler",
    },
    LvoEntry {
        offset: -774,
        name: "_LVOAddMemHandler",
    },
    LvoEntry {
        offset: -768,
        name: "_LVOCachePostDMA",
    },
    LvoEntry {
        offset: -762,
        name: "_LVOCachePreDMA",
    },
    LvoEntry {
        offset: -756,
        name: "_LVOChildWait",
    },
    LvoEntry {
        offset: -750,
        name: "_LVOChildStatus",
    },
    LvoEntry {
        offset: -744,
        name: "_LVOChildOrphan",
    },
    LvoEntry {
        offset: -738,
        name: "_LVOChildFree",
    },
    LvoEntry {
        offset: -732,
        name: "_LVOStackSwap",
    },
    LvoEntry {
        offset: -726,
        name: "_LVOColdReboot",
    },
    LvoEntry {
        offset: -720,
        name: "_LVOAttemptSemaphoreShared",
    },
    LvoEntry {
        offset: -714,
        name: "_LVOFreePooled",
    },
    LvoEntry {
        offset: -708,
        name: "_LVOAllocPooled",
    },
    LvoEntry {
        offset: -702,
        name: "_LVODeletePool",
    },
    LvoEntry {
        offset: -696,
        name: "_LVOCreatePool",
    },
    LvoEntry {
        offset: -690,
        name: "_LVOFreeVec",
    },
    LvoEntry {
        offset: -684,
        name: "_LVOAllocVec",
    },
    LvoEntry {
        offset: -678,
        name: "_LVOObtainSemaphoreShared",
    },
    LvoEntry {
        offset: -672,
        name: "_LVODeleteMsgPort",
    },
    LvoEntry {
        offset: -666,
        name: "_LVOCreateMsgPort",
    },
    LvoEntry {
        offset: -660,
        name: "_LVODeleteIORequest",
    },
    LvoEntry {
        offset: -654,
        name: "_LVOCreateIORequest",
    },
    LvoEntry {
        offset: -648,
        name: "_LVOCacheControl",
    },
    LvoEntry {
        offset: -642,
        name: "_LVOCacheClearE",
    },
    LvoEntry {
        offset: -636,
        name: "_LVOCacheClearU",
    },
    LvoEntry {
        offset: -630,
        name: "_LVOCopyMemQuick",
    },
    LvoEntry {
        offset: -624,
        name: "_LVOCopyMem",
    },
    LvoEntry {
        offset: -618,
        name: "_LVOAddMemList",
    },
    LvoEntry {
        offset: -612,
        name: "_LVOSumKickData",
    },
    LvoEntry {
        offset: -606,
        name: "_LVORemSemaphore",
    },
    LvoEntry {
        offset: -600,
        name: "_LVOAddSemaphore",
    },
    LvoEntry {
        offset: -594,
        name: "_LVOFindSemaphore",
    },
    LvoEntry {
        offset: -588,
        name: "_LVOReleaseSemaphoreList",
    },
    LvoEntry {
        offset: -582,
        name: "_LVOObtainSemaphoreList",
    },
    LvoEntry {
        offset: -576,
        name: "_LVOAttemptSemaphore",
    },
    LvoEntry {
        offset: -570,
        name: "_LVOReleaseSemaphore",
    },
    LvoEntry {
        offset: -564,
        name: "_LVOObtainSemaphore",
    },
    LvoEntry {
        offset: -558,
        name: "_LVOInitSemaphore",
    },
    LvoEntry {
        offset: -552,
        name: "_LVOOpenLibrary",
    },
    LvoEntry {
        offset: -546,
        name: "_LVOVacate",
    },
    LvoEntry {
        offset: -540,
        name: "_LVOProcure",
    },
    LvoEntry {
        offset: -534,
        name: "_LVOTypeOfMem",
    },
    LvoEntry {
        offset: -528,
        name: "_LVOGetCC",
    },
    LvoEntry {
        offset: -522,
        name: "_LVORawDoFmt",
    },
    LvoEntry {
        offset: -516,
        name: "_LVORawPutChar",
    },
    LvoEntry {
        offset: -510,
        name: "_LVORawMayGetChar",
    },
    LvoEntry {
        offset: -498,
        name: "_LVOOpenResource",
    },
    LvoEntry {
        offset: -492,
        name: "_LVORemResource",
    },
    LvoEntry {
        offset: -486,
        name: "_LVOAddResource",
    },
    LvoEntry {
        offset: -480,
        name: "_LVOAbortIO",
    },
    LvoEntry {
        offset: -474,
        name: "_LVOWaitIO",
    },
    LvoEntry {
        offset: -468,
        name: "_LVOCheckIO",
    },
    LvoEntry {
        offset: -462,
        name: "_LVOSendIO",
    },
    LvoEntry {
        offset: -456,
        name: "_LVODoIO",
    },
    LvoEntry {
        offset: -450,
        name: "_LVOCloseDevice",
    },
    LvoEntry {
        offset: -444,
        name: "_LVOOpenDevice",
    },
    LvoEntry {
        offset: -438,
        name: "_LVORemDevice",
    },
    LvoEntry {
        offset: -432,
        name: "_LVOAddDevice",
    },
    LvoEntry {
        offset: -426,
        name: "_LVOSumLibrary",
    },
    LvoEntry {
        offset: -420,
        name: "_LVOSetFunction",
    },
    LvoEntry {
        offset: -414,
        name: "_LVOCloseLibrary",
    },
    LvoEntry {
        offset: -408,
        name: "_LVOOldOpenLibrary",
    },
    LvoEntry {
        offset: -402,
        name: "_LVORemLibrary",
    },
    LvoEntry {
        offset: -396,
        name: "_LVOAddLibrary",
    },
    LvoEntry {
        offset: -390,
        name: "_LVOFindPort",
    },
    LvoEntry {
        offset: -384,
        name: "_LVOWaitPort",
    },
    LvoEntry {
        offset: -378,
        name: "_LVOReplyMsg",
    },
    LvoEntry {
        offset: -372,
        name: "_LVOGetMsg",
    },
    LvoEntry {
        offset: -366,
        name: "_LVOPutMsg",
    },
    LvoEntry {
        offset: -360,
        name: "_LVORemPort",
    },
    LvoEntry {
        offset: -354,
        name: "_LVOAddPort",
    },
    LvoEntry {
        offset: -348,
        name: "_LVOFreeTrap",
    },
    LvoEntry {
        offset: -342,
        name: "_LVOAllocTrap",
    },
    LvoEntry {
        offset: -336,
        name: "_LVOFreeSignal",
    },
    LvoEntry {
        offset: -330,
        name: "_LVOAllocSignal",
    },
    LvoEntry {
        offset: -324,
        name: "_LVOSignal",
    },
    LvoEntry {
        offset: -318,
        name: "_LVOWait",
    },
    LvoEntry {
        offset: -312,
        name: "_LVOSetExcept",
    },
    LvoEntry {
        offset: -306,
        name: "_LVOSetSignal",
    },
    LvoEntry {
        offset: -300,
        name: "_LVOSetTaskPri",
    },
    LvoEntry {
        offset: -294,
        name: "_LVOFindTask",
    },
    LvoEntry {
        offset: -288,
        name: "_LVORemTask",
    },
    LvoEntry {
        offset: -282,
        name: "_LVOAddTask",
    },
    LvoEntry {
        offset: -276,
        name: "_LVOFindName",
    },
    LvoEntry {
        offset: -270,
        name: "_LVOEnqueue",
    },
    LvoEntry {
        offset: -264,
        name: "_LVORemTail",
    },
    LvoEntry {
        offset: -258,
        name: "_LVORemHead",
    },
    LvoEntry {
        offset: -252,
        name: "_LVORemove",
    },
    LvoEntry {
        offset: -246,
        name: "_LVOAddTail",
    },
    LvoEntry {
        offset: -240,
        name: "_LVOAddHead",
    },
    LvoEntry {
        offset: -234,
        name: "_LVOInsert",
    },
    LvoEntry {
        offset: -228,
        name: "_LVOFreeEntry",
    },
    LvoEntry {
        offset: -222,
        name: "_LVOAllocEntry",
    },
    LvoEntry {
        offset: -216,
        name: "_LVOAvailMem",
    },
    LvoEntry {
        offset: -210,
        name: "_LVOFreeMem",
    },
    LvoEntry {
        offset: -204,
        name: "_LVOAllocAbs",
    },
    LvoEntry {
        offset: -198,
        name: "_LVOAllocMem",
    },
    LvoEntry {
        offset: -192,
        name: "_LVODeallocate",
    },
    LvoEntry {
        offset: -186,
        name: "_LVOAllocate",
    },
    LvoEntry {
        offset: -180,
        name: "_LVOCause",
    },
    LvoEntry {
        offset: -174,
        name: "_LVORemIntServer",
    },
    LvoEntry {
        offset: -168,
        name: "_LVOAddIntServer",
    },
    LvoEntry {
        offset: -162,
        name: "_LVOSetIntVector",
    },
    LvoEntry {
        offset: -156,
        name: "_LVOUserState",
    },
    LvoEntry {
        offset: -150,
        name: "_LVOSuperState",
    },
    LvoEntry {
        offset: -144,
        name: "_LVOSetSR",
    },
    LvoEntry {
        offset: -138,
        name: "_LVOPermit",
    },
    LvoEntry {
        offset: -132,
        name: "_LVOForbid",
    },
    LvoEntry {
        offset: -126,
        name: "_LVOEnable",
    },
    LvoEntry {
        offset: -120,
        name: "_LVODisable",
    },
    LvoEntry {
        offset: -114,
        name: "_LVODebug",
    },
    LvoEntry {
        offset: -108,
        name: "_LVOAlert",
    },
    LvoEntry {
        offset: -102,
        name: "_LVOInitResident",
    },
    LvoEntry {
        offset: -96,
        name: "_LVOFindResident",
    },
    LvoEntry {
        offset: -90,
        name: "_LVOMakeFunctions",
    },
    LvoEntry {
        offset: -84,
        name: "_LVOMakeLibrary",
    },
    LvoEntry {
        offset: -78,
        name: "_LVOInitStruct",
    },
    LvoEntry {
        offset: -72,
        name: "_LVOInitCode",
    },
    LvoEntry {
        offset: -66,
        name: "_LVOException",
    },
    LvoEntry {
        offset: -60,
        name: "_LVODispatch",
    },
    LvoEntry {
        offset: -54,
        name: "_LVOSwitch",
    },
    LvoEntry {
        offset: -48,
        name: "_LVOReschedule",
    },
    LvoEntry {
        offset: -42,
        name: "_LVOSchedule",
    },
    LvoEntry {
        offset: -36,
        name: "_LVOExitIntr",
    },
    LvoEntry {
        offset: -30,
        name: "_LVOSupervisor",
    },
];

static DOS_ENTRIES: &[LvoEntry] = &[
    LvoEntry {
        offset: -1026,
        name: "_LVOGetCurrentDir",
    },
    LvoEntry {
        offset: -1014,
        name: "_LVOVolumeRequestHook",
    },
    LvoEntry {
        offset: -996,
        name: "_LVOSetOwner",
    },
    LvoEntry {
        offset: -990,
        name: "_LVOExAllEnd",
    },
    LvoEntry {
        offset: -984,
        name: "_LVOSameDevice",
    },
    LvoEntry {
        offset: -978,
        name: "_LVODosGetString",
    },
    LvoEntry {
        offset: -972,
        name: "_LVOMatchPatternNoCase",
    },
    LvoEntry {
        offset: -966,
        name: "_LVOParsePatternNoCase",
    },
    LvoEntry {
        offset: -954,
        name: "_LVOVPrintf",
    },
    LvoEntry {
        offset: -948,
        name: "_LVOPutStr",
    },
    LvoEntry {
        offset: -942,
        name: "_LVOWriteChars",
    },
    LvoEntry {
        offset: -936,
        name: "_LVOCliInitRun",
    },
    LvoEntry {
        offset: -930,
        name: "_LVOCliInitNewcli",
    },
    LvoEntry {
        offset: -924,
        name: "_LVOCliInit",
    },
    LvoEntry {
        offset: -918,
        name: "_LVOFindVar",
    },
    LvoEntry {
        offset: -912,
        name: "_LVODeleteVar",
    },
    LvoEntry {
        offset: -906,
        name: "_LVOGetVar",
    },
    LvoEntry {
        offset: -900,
        name: "_LVOSetVar",
    },
    LvoEntry {
        offset: -894,
        name: "_LVOEndNotify",
    },
    LvoEntry {
        offset: -888,
        name: "_LVOStartNotify",
    },
    LvoEntry {
        offset: -882,
        name: "_LVOAddPart",
    },
    LvoEntry {
        offset: -876,
        name: "_LVOPathPart",
    },
    LvoEntry {
        offset: -870,
        name: "_LVOFilePart",
    },
    LvoEntry {
        offset: -858,
        name: "_LVOFreeArgs",
    },
    LvoEntry {
        offset: -846,
        name: "_LVOMatchPattern",
    },
    LvoEntry {
        offset: -840,
        name: "_LVOParsePattern",
    },
    LvoEntry {
        offset: -834,
        name: "_LVOMatchEnd",
    },
    LvoEntry {
        offset: -828,
        name: "_LVOMatchNext",
    },
    LvoEntry {
        offset: -822,
        name: "_LVOMatchFirst",
    },
    LvoEntry {
        offset: -816,
        name: "_LVOStrToLong",
    },
    LvoEntry {
        offset: -810,
        name: "_LVOReadItem",
    },
    LvoEntry {
        offset: -804,
        name: "_LVOFindArg",
    },
    LvoEntry {
        offset: -798,
        name: "_LVOReadArgs",
    },
    LvoEntry {
        offset: -792,
        name: "_LVOCheckSignal",
    },
    LvoEntry {
        offset: -786,
        name: "_LVORemSegment",
    },
    LvoEntry {
        offset: -780,
        name: "_LVOFindSegment",
    },
    LvoEntry {
        offset: -774,
        name: "_LVOAddSegment",
    },
    LvoEntry {
        offset: -768,
        name: "_LVONewLoadSeg",
    },
    LvoEntry {
        offset: -762,
        name: "_LVOInternalUnLoadSeg",
    },
    LvoEntry {
        offset: -756,
        name: "_LVOInternalLoadSeg",
    },
    LvoEntry {
        offset: -750,
        name: "_LVOStrToDate",
    },
    LvoEntry {
        offset: -744,
        name: "_LVODateToStr",
    },
    LvoEntry {
        offset: -738,
        name: "_LVOCompareDates",
    },
    LvoEntry {
        offset: -732,
        name: "_LVOAddBuffers",
    },
    LvoEntry {
        offset: -726,
        name: "_LVOInhibit",
    },
    LvoEntry {
        offset: -720,
        name: "_LVORelabel",
    },
    LvoEntry {
        offset: -714,
        name: "_LVOFormat",
    },
    LvoEntry {
        offset: -708,
        name: "_LVOIsFileSystem",
    },
    LvoEntry {
        offset: -702,
        name: "_LVOFreeDosEntry",
    },
    LvoEntry {
        offset: -696,
        name: "_LVOMakeDosEntry",
    },
    LvoEntry {
        offset: -690,
        name: "_LVONextDosEntry",
    },
    LvoEntry {
        offset: -684,
        name: "_LVOFindDosEntry",
    },
    LvoEntry {
        offset: -678,
        name: "_LVOAddDosEntry",
    },
    LvoEntry {
        offset: -672,
        name: "_LVORemDosEntry",
    },
    LvoEntry {
        offset: -666,
        name: "_LVOAttemptLockDosList",
    },
    LvoEntry {
        offset: -660,
        name: "_LVOUnLockDosList",
    },
    LvoEntry {
        offset: -654,
        name: "_LVOLockDosList",
    },
    LvoEntry {
        offset: -648,
        name: "_LVOFreeDeviceProc",
    },
    LvoEntry {
        offset: -642,
        name: "_LVOGetDeviceProc",
    },
    LvoEntry {
        offset: -636,
        name: "_LVORemAssignList",
    },
    LvoEntry {
        offset: -630,
        name: "_LVOAssignAdd",
    },
    LvoEntry {
        offset: -624,
        name: "_LVOAssignPath",
    },
    LvoEntry {
        offset: -618,
        name: "_LVOAssignLate",
    },
    LvoEntry {
        offset: -612,
        name: "_LVOAssignLock",
    },
    LvoEntry {
        offset: -606,
        name: "_LVOSystemTagList",
    },
    LvoEntry {
        offset: -600,
        name: "_LVOGetProgramDir",
    },
    LvoEntry {
        offset: -594,
        name: "_LVOSetProgramDir",
    },
    LvoEntry {
        offset: -588,
        name: "_LVOGetPrompt",
    },
    LvoEntry {
        offset: -582,
        name: "_LVOSetPrompt",
    },
    LvoEntry {
        offset: -576,
        name: "_LVOGetProgramName",
    },
    LvoEntry {
        offset: -570,
        name: "_LVOSetProgramName",
    },
    LvoEntry {
        offset: -564,
        name: "_LVOGetCurrentDirName",
    },
    LvoEntry {
        offset: -558,
        name: "_LVOSetCurrentDirName",
    },
    LvoEntry {
        offset: -552,
        name: "_LVOMaxCli",
    },
    LvoEntry {
        offset: -546,
        name: "_LVOFindCliProc",
    },
    LvoEntry {
        offset: -540,
        name: "_LVOSetArgStr",
    },
    LvoEntry {
        offset: -534,
        name: "_LVOGetArgStr",
    },
    LvoEntry {
        offset: -528,
        name: "_LVOSetFileSysTask",
    },
    LvoEntry {
        offset: -522,
        name: "_LVOGetFileSysTask",
    },
    LvoEntry {
        offset: -516,
        name: "_LVOSetConsoleTask",
    },
    LvoEntry {
        offset: -510,
        name: "_LVOGetConsoleTask",
    },
    LvoEntry {
        offset: -504,
        name: "_LVORunCommand",
    },
    LvoEntry {
        offset: -498,
        name: "_LVOCreateNewProc",
    },
    LvoEntry {
        offset: -492,
        name: "_LVOCli",
    },
    LvoEntry {
        offset: -480,
        name: "_LVOErrorReport",
    },
    LvoEntry {
        offset: -474,
        name: "_LVOPrintFault",
    },
    LvoEntry {
        offset: -468,
        name: "_LVOFault",
    },
    LvoEntry {
        offset: -462,
        name: "_LVOSetIoErr",
    },
    LvoEntry {
        offset: -456,
        name: "_LVOSetFileSize",
    },
    LvoEntry {
        offset: -450,
        name: "_LVOChangeMode",
    },
    LvoEntry {
        offset: -444,
        name: "_LVOMakeLink",
    },
    LvoEntry {
        offset: -438,
        name: "_LVOReadLink",
    },
    LvoEntry {
        offset: -432,
        name: "_LVOExAll",
    },
    LvoEntry {
        offset: -426,
        name: "_LVOSetMode",
    },
    LvoEntry {
        offset: -420,
        name: "_LVOSameLock",
    },
    LvoEntry {
        offset: -414,
        name: "_LVOSplitName",
    },
    LvoEntry {
        offset: -408,
        name: "_LVONameFromFH",
    },
    LvoEntry {
        offset: -402,
        name: "_LVONameFromLock",
    },
    LvoEntry {
        offset: -396,
        name: "_LVOSetFileDate",
    },
    LvoEntry {
        offset: -390,
        name: "_LVOExamineFH",
    },
    LvoEntry {
        offset: -384,
        name: "_LVOParentOfFH",
    },
    LvoEntry {
        offset: -378,
        name: "_LVOOpenFromLock",
    },
    LvoEntry {
        offset: -372,
        name: "_LVODupLockFromFH",
    },
    LvoEntry {
        offset: -366,
        name: "_LVOSetVBuf",
    },
    LvoEntry {
        offset: -360,
        name: "_LVOFlush",
    },
    LvoEntry {
        offset: -354,
        name: "_LVOVFPrintf",
    },
    LvoEntry {
        offset: -348,
        name: "_LVOVFWritef",
    },
    LvoEntry {
        offset: -342,
        name: "_LVOFPuts",
    },
    LvoEntry {
        offset: -336,
        name: "_LVOFGets",
    },
    LvoEntry {
        offset: -330,
        name: "_LVOFWrite",
    },
    LvoEntry {
        offset: -324,
        name: "_LVOFRead",
    },
    LvoEntry {
        offset: -318,
        name: "_LVOUnGetC",
    },
    LvoEntry {
        offset: -312,
        name: "_LVOFPutC",
    },
    LvoEntry {
        offset: -306,
        name: "_LVOFGetC",
    },
    LvoEntry {
        offset: -300,
        name: "_LVOSelectOutput",
    },
    LvoEntry {
        offset: -294,
        name: "_LVOSelectInput",
    },
    LvoEntry {
        offset: -288,
        name: "_LVOUnLockRecords",
    },
    LvoEntry {
        offset: -282,
        name: "_LVOUnLockRecord",
    },
    LvoEntry {
        offset: -276,
        name: "_LVOLockRecords",
    },
    LvoEntry {
        offset: -270,
        name: "_LVOLockRecord",
    },
    LvoEntry {
        offset: -264,
        name: "_LVOAbortPkt",
    },
    LvoEntry {
        offset: -258,
        name: "_LVOReplyPkt",
    },
    LvoEntry {
        offset: -252,
        name: "_LVOWaitPkt",
    },
    LvoEntry {
        offset: -246,
        name: "_LVOSendPkt",
    },
    LvoEntry {
        offset: -240,
        name: "_LVODoPkt",
    },
    LvoEntry {
        offset: -234,
        name: "_LVOFreeDosObject",
    },
    LvoEntry {
        offset: -228,
        name: "_LVOAllocDosObject",
    },
    LvoEntry {
        offset: -222,
        name: "_LVOExecute",
    },
    LvoEntry {
        offset: -216,
        name: "_LVOIsInteractive",
    },
    LvoEntry {
        offset: -210,
        name: "_LVOParentDir",
    },
    LvoEntry {
        offset: -204,
        name: "_LVOWaitForChar",
    },
    LvoEntry {
        offset: -198,
        name: "_LVODelay",
    },
    LvoEntry {
        offset: -192,
        name: "_LVODateStamp",
    },
    LvoEntry {
        offset: -186,
        name: "_LVOSetProtection",
    },
    LvoEntry {
        offset: -180,
        name: "_LVOSetComment",
    },
    LvoEntry {
        offset: -174,
        name: "_LVODeviceProc",
    },
    LvoEntry {
        offset: -156,
        name: "_LVOUnLoadSeg",
    },
    LvoEntry {
        offset: -150,
        name: "_LVOLoadSeg",
    },
    LvoEntry {
        offset: -144,
        name: "_LVOExit",
    },
    LvoEntry {
        offset: -138,
        name: "_LVOCreateProc",
    },
    LvoEntry {
        offset: -132,
        name: "_LVOIoErr",
    },
    LvoEntry {
        offset: -126,
        name: "_LVOCurrentDir",
    },
    LvoEntry {
        offset: -120,
        name: "_LVOCreateDir",
    },
    LvoEntry {
        offset: -114,
        name: "_LVOInfo",
    },
    LvoEntry {
        offset: -108,
        name: "_LVOExNext",
    },
    LvoEntry {
        offset: -102,
        name: "_LVOExamine",
    },
    LvoEntry {
        offset: -96,
        name: "_LVODupLock",
    },
    LvoEntry {
        offset: -90,
        name: "_LVOUnLock",
    },
    LvoEntry {
        offset: -84,
        name: "_LVOLock",
    },
    LvoEntry {
        offset: -78,
        name: "_LVORename",
    },
    LvoEntry {
        offset: -72,
        name: "_LVODeleteFile",
    },
    LvoEntry {
        offset: -66,
        name: "_LVOSeek",
    },
    LvoEntry {
        offset: -60,
        name: "_LVOOutput",
    },
    LvoEntry {
        offset: -54,
        name: "_LVOInput",
    },
    LvoEntry {
        offset: -48,
        name: "_LVOWrite",
    },
    LvoEntry {
        offset: -42,
        name: "_LVORead",
    },
    LvoEntry {
        offset: -36,
        name: "_LVOClose",
    },
    LvoEntry {
        offset: -30,
        name: "_LVOOpen",
    },
];

static INTUITION_ENTRIES: &[LvoEntry] = &[
    LvoEntry {
        offset: -840,
        name: "_LVOHideWindow",
    },
    LvoEntry {
        offset: -834,
        name: "_LVOShowWindow",
    },
    LvoEntry {
        offset: -828,
        name: "_LVOHelpControl",
    },
    LvoEntry {
        offset: -822,
        name: "_LVOTimedDisplayAlert",
    },
    LvoEntry {
        offset: -816,
        name: "_LVOSetWindowPointerA",
    },
    LvoEntry {
        offset: -810,
        name: "_LVODoGadgetMethodA",
    },
    LvoEntry {
        offset: -804,
        name: "_LVOLendMenus",
    },
    LvoEntry {
        offset: -798,
        name: "_LVOScrollWindowRaster",
    },
    LvoEntry {
        offset: -792,
        name: "_LVOScreenPosition",
    },
    LvoEntry {
        offset: -786,
        name: "_LVOScreenDepth",
    },
    LvoEntry {
        offset: -780,
        name: "_LVOChangeScreenBuffer",
    },
    LvoEntry {
        offset: -774,
        name: "_LVOFreeScreenBuffer",
    },
    LvoEntry {
        offset: -768,
        name: "_LVOAllocScreenBuffer",
    },
    LvoEntry {
        offset: -714,
        name: "_LVOFreeClass",
    },
    LvoEntry {
        offset: -708,
        name: "_LVORemoveClass",
    },
    LvoEntry {
        offset: -702,
        name: "_LVOResetMenuStrip",
    },
    LvoEntry {
        offset: -696,
        name: "_LVOFreeScreenDrawInfo",
    },
    LvoEntry {
        offset: -690,
        name: "_LVOGetScreenDrawInfo",
    },
    LvoEntry {
        offset: -684,
        name: "_LVOAddClass",
    },
    LvoEntry {
        offset: -678,
        name: "_LVOMakeClass",
    },
    LvoEntry {
        offset: -666,
        name: "_LVONextObject",
    },
    LvoEntry {
        offset: -660,
        name: "_LVOSetGadgetAttrsA",
    },
    LvoEntry {
        offset: -654,
        name: "_LVOGetAttr",
    },
    LvoEntry {
        offset: -648,
        name: "_LVOSetAttrsA",
    },
    LvoEntry {
        offset: -642,
        name: "_LVODisposeObject",
    },
    LvoEntry {
        offset: -636,
        name: "_LVONewObjectA",
    },
    LvoEntry {
        offset: -630,
        name: "_LVOEraseImage",
    },
    LvoEntry {
        offset: -624,
        name: "_LVOPointInImage",
    },
    LvoEntry {
        offset: -618,
        name: "_LVODrawImageState",
    },
    LvoEntry {
        offset: -612,
        name: "_LVOOpenScreenTagList",
    },
    LvoEntry {
        offset: -606,
        name: "_LVOOpenWindowTagList",
    },
    LvoEntry {
        offset: -600,
        name: "_LVOSysReqHandler",
    },
    LvoEntry {
        offset: -594,
        name: "_LVOBuildEasyRequestArgs",
    },
    LvoEntry {
        offset: -588,
        name: "_LVOEasyRequestArgs",
    },
    LvoEntry {
        offset: -582,
        name: "_LVOGetDefaultPubScreen",
    },
    LvoEntry {
        offset: -570,
        name: "_LVOGadgetMouse",
    },
    LvoEntry {
        offset: -564,
        name: "_LVOReleaseGIRPort",
    },
    LvoEntry {
        offset: -558,
        name: "_LVOObtainGIRPort",
    },
    LvoEntry {
        offset: -552,
        name: "_LVOPubScreenStatus",
    },
    LvoEntry {
        offset: -546,
        name: "_LVOSetPubScreenModes",
    },
    LvoEntry {
        offset: -540,
        name: "_LVOSetDefaultPubScreen",
    },
    LvoEntry {
        offset: -534,
        name: "_LVONextPubScreen",
    },
    LvoEntry {
        offset: -528,
        name: "_LVOUnlockPubScreenList",
    },
    LvoEntry {
        offset: -522,
        name: "_LVOLockPubScreenList",
    },
    LvoEntry {
        offset: -516,
        name: "_LVOUnlockPubScreen",
    },
    LvoEntry {
        offset: -510,
        name: "_LVOLockPubScreen",
    },
    LvoEntry {
        offset: -504,
        name: "_LVOZipWindow",
    },
    LvoEntry {
        offset: -498,
        name: "_LVOSetMouseQueue",
    },
    LvoEntry {
        offset: -492,
        name: "_LVOSetEditHook",
    },
    LvoEntry {
        offset: -486,
        name: "_LVOChangeWindowBox",
    },
    LvoEntry {
        offset: -480,
        name: "_LVOMoveWindowInFrontOf",
    },
    LvoEntry {
        offset: -474,
        name: "_LVOQueryOverscan",
    },
    LvoEntry {
        offset: -468,
        name: "_LVONewModifyProp",
    },
    LvoEntry {
        offset: -462,
        name: "_LVOActivateGadget",
    },
    LvoEntry {
        offset: -456,
        name: "_LVORefreshWindowFrame",
    },
    LvoEntry {
        offset: -450,
        name: "_LVOActivateWindow",
    },
    LvoEntry {
        offset: -444,
        name: "_LVORemoveGList",
    },
    LvoEntry {
        offset: -438,
        name: "_LVOAddGList",
    },
    LvoEntry {
        offset: -432,
        name: "_LVORefreshGList",
    },
    LvoEntry {
        offset: -426,
        name: "_LVOGetScreenData",
    },
    LvoEntry {
        offset: -420,
        name: "_LVOUnlockIBase",
    },
    LvoEntry {
        offset: -414,
        name: "_LVOLockIBase",
    },
    LvoEntry {
        offset: -408,
        name: "_LVOFreeRemember",
    },
    LvoEntry {
        offset: -402,
        name: "_LVOAlohaWorkbench",
    },
    LvoEntry {
        offset: -396,
        name: "_LVOAllocRemember",
    },
    LvoEntry {
        offset: -390,
        name: "_LVORethinkDisplay",
    },
    LvoEntry {
        offset: -384,
        name: "_LVORemakeDisplay",
    },
    LvoEntry {
        offset: -378,
        name: "_LVOMakeScreen",
    },
    LvoEntry {
        offset: -372,
        name: "_LVOFreeSysRequest",
    },
    LvoEntry {
        offset: -366,
        name: "_LVOEndRefresh",
    },
    LvoEntry {
        offset: -360,
        name: "_LVOBuildSysRequest",
    },
    LvoEntry {
        offset: -354,
        name: "_LVOBeginRefresh",
    },
    LvoEntry {
        offset: -348,
        name: "_LVOAutoRequest",
    },
    LvoEntry {
        offset: -342,
        name: "_LVOWBenchToFront",
    },
    LvoEntry {
        offset: -336,
        name: "_LVOWBenchToBack",
    },
    LvoEntry {
        offset: -330,
        name: "_LVOIntuiTextLength",
    },
    LvoEntry {
        offset: -324,
        name: "_LVOSetPrefs",
    },
    LvoEntry {
        offset: -318,
        name: "_LVOWindowLimits",
    },
    LvoEntry {
        offset: -312,
        name: "_LVOWindowToFront",
    },
    LvoEntry {
        offset: -306,
        name: "_LVOWindowToBack",
    },
    LvoEntry {
        offset: -300,
        name: "_LVOViewPortAddress",
    },
    LvoEntry {
        offset: -294,
        name: "_LVOViewAddress",
    },
    LvoEntry {
        offset: -288,
        name: "_LVOSizeWindow",
    },
    LvoEntry {
        offset: -282,
        name: "_LVOShowTitle",
    },
    LvoEntry {
        offset: -276,
        name: "_LVOSetWindowTitles",
    },
    LvoEntry {
        offset: -270,
        name: "_LVOSetPointer",
    },
    LvoEntry {
        offset: -264,
        name: "_LVOSetMenuStrip",
    },
    LvoEntry {
        offset: -258,
        name: "_LVOSetDMRequest",
    },
    LvoEntry {
        offset: -252,
        name: "_LVOScreenToFront",
    },
    LvoEntry {
        offset: -246,
        name: "_LVOScreenToBack",
    },
    LvoEntry {
        offset: -240,
        name: "_LVORequest",
    },
    LvoEntry {
        offset: -234,
        name: "_LVOReportMouse",
    },
    LvoEntry {
        offset: -228,
        name: "_LVORemoveGadget",
    },
    LvoEntry {
        offset: -222,
        name: "_LVORefreshGadgets",
    },
    LvoEntry {
        offset: -216,
        name: "_LVOPrintIText",
    },
    LvoEntry {
        offset: -210,
        name: "_LVOOpenWorkBench",
    },
    LvoEntry {
        offset: -204,
        name: "_LVOOpenWindow",
    },
    LvoEntry {
        offset: -198,
        name: "_LVOOpenScreen",
    },
    LvoEntry {
        offset: -192,
        name: "_LVOOnMenu",
    },
    LvoEntry {
        offset: -186,
        name: "_LVOOnGadget",
    },
    LvoEntry {
        offset: -180,
        name: "_LVOOffMenu",
    },
    LvoEntry {
        offset: -174,
        name: "_LVOOffGadget",
    },
    LvoEntry {
        offset: -168,
        name: "_LVOMoveWindow",
    },
    LvoEntry {
        offset: -162,
        name: "_LVOMoveScreen",
    },
    LvoEntry {
        offset: -156,
        name: "_LVOModifyProp",
    },
    LvoEntry {
        offset: -150,
        name: "_LVOModifyIDCMP",
    },
    LvoEntry {
        offset: -144,
        name: "_LVOItemAddress",
    },
    LvoEntry {
        offset: -138,
        name: "_LVOInitRequester",
    },
    LvoEntry {
        offset: -132,
        name: "_LVOGetPrefs",
    },
    LvoEntry {
        offset: -126,
        name: "_LVOGetDefPrefs",
    },
    LvoEntry {
        offset: -120,
        name: "_LVOEndRequest",
    },
    LvoEntry {
        offset: -114,
        name: "_LVODrawImage",
    },
    LvoEntry {
        offset: -108,
        name: "_LVODrawBorder",
    },
    LvoEntry {
        offset: -102,
        name: "_LVODoubleClick",
    },
    LvoEntry {
        offset: -96,
        name: "_LVODisplayBeep",
    },
    LvoEntry {
        offset: -90,
        name: "_LVODisplayAlert",
    },
    LvoEntry {
        offset: -84,
        name: "_LVOCurrentTime",
    },
    LvoEntry {
        offset: -78,
        name: "_LVOCloseWorkBench",
    },
    LvoEntry {
        offset: -72,
        name: "_LVOCloseWindow",
    },
    LvoEntry {
        offset: -66,
        name: "_LVOCloseScreen",
    },
    LvoEntry {
        offset: -60,
        name: "_LVOClearPointer",
    },
    LvoEntry {
        offset: -54,
        name: "_LVOClearMenuStrip",
    },
    LvoEntry {
        offset: -48,
        name: "_LVOClearDMRequest",
    },
    LvoEntry {
        offset: -42,
        name: "_LVOAddGadget",
    },
    LvoEntry {
        offset: -36,
        name: "_LVOIntuition",
    },
    LvoEntry {
        offset: -30,
        name: "_LVOOpenIntuition",
    },
];

static GRAPHICS_ENTRIES: &[LvoEntry] = &[
    LvoEntry {
        offset: -1056,
        name: "_LVOWriteChunkyPixels",
    },
    LvoEntry {
        offset: -1050,
        name: "_LVOBestModeIDA",
    },
    LvoEntry {
        offset: -1044,
        name: "_LVOGetRPAttrsA",
    },
    LvoEntry {
        offset: -1038,
        name: "_LVOSetRPAttrsA",
    },
    LvoEntry {
        offset: -1032,
        name: "_LVOFreeSpriteData",
    },
    LvoEntry {
        offset: -1026,
        name: "_LVOChangeExtSpriteA",
    },
    LvoEntry {
        offset: -1020,
        name: "_LVOAllocSpriteDataA",
    },
    LvoEntry {
        offset: -1008,
        name: "_LVOFindColor",
    },
    LvoEntry {
        offset: -1002,
        name: "_LVOScrollRasterBF",
    },
    LvoEntry {
        offset: -996,
        name: "_LVOSetRGB32CM",
    },
    LvoEntry {
        offset: -990,
        name: "_LVOSetMaxPen",
    },
    LvoEntry {
        offset: -984,
        name: "_LVOSetWriteMask",
    },
    LvoEntry {
        offset: -978,
        name: "_LVOSetOutlinePen",
    },
    LvoEntry {
        offset: -972,
        name: "_LVOFreeDBufInfo",
    },
    LvoEntry {
        offset: -966,
        name: "_LVOAllocDBufInfo",
    },
    LvoEntry {
        offset: -960,
        name: "_LVOGetBitMapAttr",
    },
    LvoEntry {
        offset: -954,
        name: "_LVOObtainPen",
    },
    LvoEntry {
        offset: -948,
        name: "_LVOReleasePen",
    },
    LvoEntry {
        offset: -942,
        name: "_LVOChangeVPBitMap",
    },
    LvoEntry {
        offset: -936,
        name: "_LVOCoerceMode",
    },
    LvoEntry {
        offset: -930,
        name: "_LVOGetExtSpriteA",
    },
    LvoEntry {
        offset: -924,
        name: "_LVOFreeBitMap",
    },
    LvoEntry {
        offset: -918,
        name: "_LVOAllocBitMap",
    },
    LvoEntry {
        offset: -900,
        name: "_LVOGetRGB32",
    },
    LvoEntry {
        offset: -894,
        name: "_LVOSetABPenDrMd",
    },
    LvoEntry {
        offset: -888,
        name: "_LVOSetChipRev",
    },
    LvoEntry {
        offset: -882,
        name: "_LVOLoadRGB32",
    },
    LvoEntry {
        offset: -876,
        name: "_LVOGetOutlinePen",
    },
    LvoEntry {
        offset: -870,
        name: "_LVOGetDrMd",
    },
    LvoEntry {
        offset: -864,
        name: "_LVOGetBPen",
    },
    LvoEntry {
        offset: -858,
        name: "_LVOGetAPen",
    },
    LvoEntry {
        offset: -852,
        name: "_LVOSetRGB32",
    },
    LvoEntry {
        offset: -840,
        name: "_LVOObtainBestPenA",
    },
    LvoEntry {
        offset: -834,
        name: "_LVOAttachPalExtra",
    },
    LvoEntry {
        offset: -828,
        name: "_LVOCalcIVG",
    },
    LvoEntry {
        offset: -822,
        name: "_LVOStripFont",
    },
    LvoEntry {
        offset: -816,
        name: "_LVOExtendFont",
    },
    LvoEntry {
        offset: -810,
        name: "_LVOEraseRect",
    },
    LvoEntry {
        offset: -804,
        name: "_LVOWeighTAMatch",
    },
    LvoEntry {
        offset: -798,
        name: "_LVOModeNotAvailable",
    },
    LvoEntry {
        offset: -792,
        name: "_LVOGetVPModeID",
    },
    LvoEntry {
        offset: -786,
        name: "_LVOWritePixelArray8",
    },
    LvoEntry {
        offset: -780,
        name: "_LVOReadPixelArray8",
    },
    LvoEntry {
        offset: -774,
        name: "_LVOWritePixelLine8",
    },
    LvoEntry {
        offset: -768,
        name: "_LVOReadPixelLine8",
    },
    LvoEntry {
        offset: -762,
        name: "_LVOFontExtent",
    },
    LvoEntry {
        offset: -756,
        name: "_LVOGetDisplayInfoData",
    },
    LvoEntry {
        offset: -732,
        name: "_LVONextDisplayInfo",
    },
    LvoEntry {
        offset: -726,
        name: "_LVOFindDisplayInfo",
    },
    LvoEntry {
        offset: -720,
        name: "_LVOCloseMonitor",
    },
    LvoEntry {
        offset: -714,
        name: "_LVOOpenMonitor",
    },
    LvoEntry {
        offset: -708,
        name: "_LVOVideoControl",
    },
    LvoEntry {
        offset: -702,
        name: "_LVOGfxLookUp",
    },
    LvoEntry {
        offset: -696,
        name: "_LVOTextFit",
    },
    LvoEntry {
        offset: -690,
        name: "_LVOTextExtent",
    },
    LvoEntry {
        offset: -684,
        name: "_LVOScalerDiv",
    },
    LvoEntry {
        offset: -678,
        name: "_LVOBitMapScale",
    },
    LvoEntry {
        offset: -672,
        name: "_LVOGfxAssociate",
    },
    LvoEntry {
        offset: -666,
        name: "_LVOGfxFree",
    },
    LvoEntry {
        offset: -660,
        name: "_LVOGfxNew",
    },
    LvoEntry {
        offset: -654,
        name: "_LVOAttemptLockLayerRom",
    },
    LvoEntry {
        offset: -636,
        name: "_LVOBltMaskBitMapRastPort",
    },
    LvoEntry {
        offset: -630,
        name: "_LVOSetRGB4CM",
    },
    LvoEntry {
        offset: -624,
        name: "_LVOAndRegionRegion",
    },
    LvoEntry {
        offset: -618,
        name: "_LVOXorRegionRegion",
    },
    LvoEntry {
        offset: -612,
        name: "_LVOOrRegionRegion",
    },
    LvoEntry {
        offset: -606,
        name: "_LVOBltBitMapRastPort",
    },
    LvoEntry {
        offset: -600,
        name: "_LVOFreeGBuffers",
    },
    LvoEntry {
        offset: -594,
        name: "_LVOUCopperListInit",
    },
    LvoEntry {
        offset: -588,
        name: "_LVOScrollVPort",
    },
    LvoEntry {
        offset: -582,
        name: "_LVOGetRGB4",
    },
    LvoEntry {
        offset: -576,
        name: "_LVOFreeColorMap",
    },
    LvoEntry {
        offset: -570,
        name: "_LVOGetColorMap",
    },
    LvoEntry {
        offset: -564,
        name: "_LVOFreeCprList",
    },
    LvoEntry {
        offset: -558,
        name: "_LVOXorRectRegion",
    },
    LvoEntry {
        offset: -552,
        name: "_LVOClipBlit",
    },
    LvoEntry {
        offset: -546,
        name: "_LVOFreeCopList",
    },
    LvoEntry {
        offset: -540,
        name: "_LVOFreeVPortCopLists",
    },
    LvoEntry {
        offset: -534,
        name: "_LVODisposeRegion",
    },
    LvoEntry {
        offset: -528,
        name: "_LVOClearRegion",
    },
    LvoEntry {
        offset: -522,
        name: "_LVOClearRectRegion",
    },
    LvoEntry {
        offset: -516,
        name: "_LVONewRegion",
    },
    LvoEntry {
        offset: -510,
        name: "_LVOOrRectRegion",
    },
    LvoEntry {
        offset: -504,
        name: "_LVOAndRectRegion",
    },
    LvoEntry {
        offset: -498,
        name: "_LVOFreeRaster",
    },
    LvoEntry {
        offset: -492,
        name: "_LVOAllocRaster",
    },
    LvoEntry {
        offset: -486,
        name: "_LVORemFont",
    },
    LvoEntry {
        offset: -480,
        name: "_LVOAddFont",
    },
    LvoEntry {
        offset: -474,
        name: "_LVOAskFont",
    },
    LvoEntry {
        offset: -468,
        name: "_LVOInitTmpRas",
    },
    LvoEntry {
        offset: -462,
        name: "_LVODisownBlitter",
    },
    LvoEntry {
        offset: -456,
        name: "_LVOOwnBlitter",
    },
    LvoEntry {
        offset: -450,
        name: "_LVOCopySBitMap",
    },
    LvoEntry {
        offset: -444,
        name: "_LVOSyncSBitMap",
    },
    LvoEntry {
        offset: -438,
        name: "_LVOUnlockLayerRom",
    },
    LvoEntry {
        offset: -432,
        name: "_LVOLockLayerRom",
    },
    LvoEntry {
        offset: -426,
        name: "_LVOMoveSprite",
    },
    LvoEntry {
        offset: -420,
        name: "_LVOChangeSprite",
    },
    LvoEntry {
        offset: -414,
        name: "_LVOFreeSprite",
    },
    LvoEntry {
        offset: -408,
        name: "_LVOGetSprite",
    },
    LvoEntry {
        offset: -402,
        name: "_LVOWaitBOVP",
    },
    LvoEntry {
        offset: -396,
        name: "_LVOScrollRaster",
    },
    LvoEntry {
        offset: -390,
        name: "_LVOInitBitMap",
    },
    LvoEntry {
        offset: -384,
        name: "_LVOVBeamPos",
    },
    LvoEntry {
        offset: -378,
        name: "_LVOCWait",
    },
    LvoEntry {
        offset: -372,
        name: "_LVOCMove",
    },
    LvoEntry {
        offset: -366,
        name: "_LVOCBump",
    },
    LvoEntry {
        offset: -360,
        name: "_LVOInitView",
    },
    LvoEntry {
        offset: -354,
        name: "_LVOSetDrMd",
    },
    LvoEntry {
        offset: -348,
        name: "_LVOSetBPen",
    },
    LvoEntry {
        offset: -342,
        name: "_LVOSetAPen",
    },
    LvoEntry {
        offset: -336,
        name: "_LVOPolyDraw",
    },
    LvoEntry {
        offset: -330,
        name: "_LVOFlood",
    },
    LvoEntry {
        offset: -324,
        name: "_LVOWritePixel",
    },
    LvoEntry {
        offset: -318,
        name: "_LVOReadPixel",
    },
    LvoEntry {
        offset: -312,
        name: "_LVOBltPattern",
    },
    LvoEntry {
        offset: -306,
        name: "_LVORectFill",
    },
    LvoEntry {
        offset: -300,
        name: "_LVOBltClear",
    },
    LvoEntry {
        offset: -294,
        name: "_LVOQBSBlit",
    },
    LvoEntry {
        offset: -288,
        name: "_LVOSetRGB4",
    },
    LvoEntry {
        offset: -282,
        name: "_LVOInitArea",
    },
    LvoEntry {
        offset: -276,
        name: "_LVOQBlit",
    },
    LvoEntry {
        offset: -270,
        name: "_LVOWaitTOF",
    },
    LvoEntry {
        offset: -264,
        name: "_LVOAreaEnd",
    },
    LvoEntry {
        offset: -258,
        name: "_LVOAreaDraw",
    },
    LvoEntry {
        offset: -252,
        name: "_LVOAreaMove",
    },
    LvoEntry {
        offset: -246,
        name: "_LVODraw",
    },
    LvoEntry {
        offset: -240,
        name: "_LVOMove",
    },
    LvoEntry {
        offset: -234,
        name: "_LVOSetRast",
    },
    LvoEntry {
        offset: -228,
        name: "_LVOWaitBlit",
    },
    LvoEntry {
        offset: -222,
        name: "_LVOLoadView",
    },
    LvoEntry {
        offset: -216,
        name: "_LVOMakeVPort",
    },
    LvoEntry {
        offset: -210,
        name: "_LVOMrgCop",
    },
    LvoEntry {
        offset: -204,
        name: "_LVOInitVPort",
    },
    LvoEntry {
        offset: -198,
        name: "_LVOInitRastPort",
    },
    LvoEntry {
        offset: -192,
        name: "_LVOLoadRGB4",
    },
    LvoEntry {
        offset: -186,
        name: "_LVOAreaEllipse",
    },
    LvoEntry {
        offset: -180,
        name: "_LVODrawEllipse",
    },
    LvoEntry {
        offset: -174,
        name: "_LVOInitGMasks",
    },
    LvoEntry {
        offset: -168,
        name: "_LVOGetGBuffers",
    },
    LvoEntry {
        offset: -162,
        name: "_LVOAnimate",
    },
    LvoEntry {
        offset: -156,
        name: "_LVOAddAnimOb",
    },
    LvoEntry {
        offset: -150,
        name: "_LVOSortGList",
    },
    LvoEntry {
        offset: -144,
        name: "_LVOSetCollision",
    },
    LvoEntry {
        offset: -138,
        name: "_LVORemVSprite",
    },
    LvoEntry {
        offset: -132,
        name: "_LVORemIBob",
    },
    LvoEntry {
        offset: -126,
        name: "_LVOInitMasks",
    },
    LvoEntry {
        offset: -120,
        name: "_LVOInitGels",
    },
    LvoEntry {
        offset: -114,
        name: "_LVODrawGList",
    },
    LvoEntry {
        offset: -108,
        name: "_LVODoCollision",
    },
    LvoEntry {
        offset: -102,
        name: "_LVOAddVSprite",
    },
    LvoEntry {
        offset: -96,
        name: "_LVOAddBob",
    },
    LvoEntry {
        offset: -90,
        name: "_LVOSetSoftStyle",
    },
    LvoEntry {
        offset: -84,
        name: "_LVOAskSoftStyle",
    },
    LvoEntry {
        offset: -78,
        name: "_LVOCloseFont",
    },
    LvoEntry {
        offset: -72,
        name: "_LVOOpenFont",
    },
    LvoEntry {
        offset: -66,
        name: "_LVOSetFont",
    },
    LvoEntry {
        offset: -60,
        name: "_LVOText",
    },
    LvoEntry {
        offset: -54,
        name: "_LVOTextLength",
    },
    LvoEntry {
        offset: -48,
        name: "_LVOClearScreen",
    },
    LvoEntry {
        offset: -42,
        name: "_LVOClearEOL",
    },
    LvoEntry {
        offset: -36,
        name: "_LVOBltTemplate",
    },
    LvoEntry {
        offset: -30,
        name: "_LVOBltBitMap",
    },
];

static ALL_LIBRARIES: &[Library] = &[
    Library {
        name: "exec",
        entries: EXEC_ENTRIES,
    },
    Library {
        name: "dos",
        entries: DOS_ENTRIES,
    },
    Library {
        name: "intuition",
        entries: INTUITION_ENTRIES,
    },
    Library {
        name: "graphics",
        entries: GRAPHICS_ENTRIES,
    },
];

/// Look up an LVO name by library name and offset.
///
/// Uses binary search since entries are sorted by offset.
pub fn lookup_lvo(library_name: &str, offset: i16) -> Option<&'static str> {
    let lib = ALL_LIBRARIES.iter().find(|l| l.name == library_name)?;
    lib.entries
        .binary_search_by(|e| e.offset.cmp(&offset))
        .ok()
        .map(|idx| lib.entries[idx].name)
}

/// Returns all built-in library definitions.
pub fn all_libraries() -> &'static [Library] {
    ALL_LIBRARIES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_exec_open_library() {
        assert_eq!(lookup_lvo("exec", -552), Some("_LVOOpenLibrary"));
    }

    #[test]
    fn lookup_exec_close_library() {
        assert_eq!(lookup_lvo("exec", -414), Some("_LVOCloseLibrary"));
    }

    /// Offsets that are widely quoted in Amiga documentation and source code.
    /// They are spread through each table so that a skipped slot anywhere
    /// moves at least one of them.
    #[test]
    fn well_known_offsets() {
        let known: &[(&str, i16, &str)] = &[
            ("exec", -198, "AllocMem"),
            ("exec", -210, "FreeMem"),
            ("exec", -294, "FindTask"),
            ("exec", -318, "Wait"),
            ("exec", -372, "GetMsg"),
            ("exec", -378, "ReplyMsg"),
            ("exec", -384, "WaitPort"),
            ("exec", -408, "OldOpenLibrary"),
            ("exec", -444, "OpenDevice"),
            ("exec", -456, "DoIO"),
            ("exec", -522, "RawDoFmt"),
            ("exec", -552, "OpenLibrary"),
            ("exec", -624, "CopyMem"),
            ("exec", -684, "AllocVec"),
            ("exec", -726, "ColdReboot"),
            ("dos", -30, "Open"),
            ("dos", -48, "Write"),
            ("dos", -132, "IoErr"),
            ("dos", -150, "LoadSeg"),
            ("dos", -198, "Delay"),
            ("dos", -222, "Execute"),
            ("dos", -606, "SystemTagList"),
            ("dos", -798, "ReadArgs"),
            ("dos", -948, "PutStr"),
            ("dos", -954, "VPrintf"),
            ("intuition", -72, "CloseWindow"),
            ("intuition", -204, "OpenWindow"),
            ("intuition", -264, "SetMenuStrip"),
            ("intuition", -588, "EasyRequestArgs"),
            ("intuition", -606, "OpenWindowTagList"),
            ("intuition", -612, "OpenScreenTagList"),
            ("graphics", -60, "Text"),
            ("graphics", -192, "LoadRGB4"),
            ("graphics", -222, "LoadView"),
            ("graphics", -228, "WaitBlit"),
            ("graphics", -240, "Move"),
            ("graphics", -246, "Draw"),
            ("graphics", -270, "WaitTOF"),
            ("graphics", -306, "RectFill"),
            ("graphics", -456, "OwnBlitter"),
            ("graphics", -918, "AllocBitMap"),
        ];
        for &(library, offset, name) in known {
            assert_eq!(
                lookup_lvo(library, offset),
                Some(format!("_LVO{name}").as_str()),
                "{library} {offset}"
            );
        }
    }

    #[test]
    fn offsets_are_whole_vectors() {
        for lib in all_libraries() {
            for entry in lib.entries {
                assert!(entry.offset <= -30 && entry.offset % 6 == 0, "{entry:?}");
            }
        }
    }

    #[test]
    fn names_are_unique_within_a_library() {
        for lib in all_libraries() {
            let names: std::collections::BTreeSet<_> = lib.entries.iter().map(|e| e.name).collect();
            assert_eq!(names.len(), lib.entries.len(), "{}", lib.name);
        }
    }

    #[test]
    fn lookup_exec_forbid() {
        assert_eq!(lookup_lvo("exec", -132), Some("_LVOForbid"));
    }

    #[test]
    fn lookup_dos_open() {
        assert_eq!(lookup_lvo("dos", -30), Some("_LVOOpen"));
    }

    #[test]
    fn lookup_unknown_offset() {
        assert_eq!(lookup_lvo("exec", -999), None);
    }

    #[test]
    fn lookup_unknown_library() {
        assert_eq!(lookup_lvo("nonexistent", -552), None);
    }

    #[test]
    fn all_libraries_has_four() {
        assert_eq!(all_libraries().len(), 4);
    }

    #[test]
    fn entries_sorted_by_offset() {
        // Verify our sort invariant holds for all libraries
        for lib in all_libraries() {
            for window in lib.entries.windows(2) {
                assert!(
                    window[0].offset < window[1].offset,
                    "Library '{}': offset {} should be < {}",
                    lib.name,
                    window[0].offset,
                    window[1].offset,
                );
            }
        }
    }
}
