# Amiga System Symbols (LVO Tables)

## Overview

Amiga OS libraries are accessed through base pointers and negative offsets. When a program calls a library function, it uses a pattern like:

```asm
move.l  4.w,a6          ; Load ExecBase
jsr     -552(a6)        ; Call OpenLibrary
```

The negative offset `-552` corresponds to `_LVOOpenLibrary`. These Library Vector Offsets (LVOs) are standardized and can be resolved to human-readable names during disassembly.

## Common Pattern

```asm
; Open a library
move.l  4.w,a6              ; a6 = ExecBase (always at address 4)
lea     dosName(pc),a1      ; a1 = "dos.library"
moveq   #0,d0               ; d0 = any version
jsr     _LVOOpenLibrary(a6) ; -552(a6)
move.l  d0,_DOSBase         ; save library base

; Use the library
move.l  _DOSBase,a6
jsr     _LVOOpen(a6)        ; -30(a6) in dos.library
```

## Library Base Tracking Heuristics

For disassembly annotation:
- `a6` is typically `SysBase` (ExecBase) at program start
- `move.l $4.w,a6` loads ExecBase
- After `jsr _LVOOpenLibrary(a6)` + `move.l d0,aX`, register `aX` holds the new library base
- Track register assignments to resolve subsequent library calls

---

## exec.library (SysBase - always at address $4)

| Offset | Decimal | LVO Name | Description |
|--------|---------|----------|-------------|
| -0x1E | -30 | _LVOSupervisor | Run code in supervisor mode |
| -0x24 | -36 | _LVOExitIntr | Exit from interrupt |
| -0x2A | -42 | _LVOSchedule | Schedule next task |
| -0x30 | -48 | _LVOReschedule | Reschedule processor |
| -0x36 | -54 | _LVOSwitch | Switch to waiting task |
| -0x3C | -60 | _LVODispatch | Dispatch a task |
| -0x42 | -66 | _LVOException | Process task exception |
| -0x48 | -72 | _LVOInitCode | Initialize resident code |
| -0x4E | -78 | _LVOInitStruct | Initialize memory from table |
| -0x54 | -84 | _LVOMakeLibrary | Create a library |
| -0x5A | -90 | _LVOMakeFunctions | Create jump table |
| -0x60 | -96 | _LVOFindResident | Find a resident module |
| -0x66 | -102 | _LVOInitResident | Initialize a resident module |
| -0x6C | -108 | _LVOAlert | Alert (system failure) |
| -0x72 | -114 | _LVODebug | Enter debugger |
| -0x78 | -120 | _LVODisable | Disable interrupts |
| -0x7E | -126 | _LVOEnable | Enable interrupts |
| -0x84 | -132 | _LVOForbid | Forbid task switching |
| -0x8A | -138 | _LVOPermit | Permit task switching |
| -0x90 | -144 | _LVOSetSR | Set status register |
| -0x96 | -150 | _LVOSuperState | Enter supervisor state |
| -0x9C | -156 | _LVOUserState | Return to user state |
| -0xA2 | -162 | _LVOSetIntVector | Set interrupt vector |
| -0xA8 | -168 | _LVOAddIntServer | Add interrupt server |
| -0xAE | -174 | _LVORemIntServer | Remove interrupt server |
| -0xB4 | -180 | _LVOCause | Cause a software interrupt |
| -0xBA | -186 | _LVOAllocate | Allocate from memory region |
| -0xC0 | -192 | _LVODeallocate | Deallocate to memory region |
| -0xC6 | -198 | _LVOAllocMem | Allocate memory |
| -0xCC | -204 | _LVOAllocAbs | Allocate absolute memory |
| -0xD2 | -210 | _LVOFreeMem | Free memory |
| -0xD8 | -216 | _LVOAvailMem | Query available memory |
| -0xDE | -222 | _LVOAllocEntry | Allocate memory entries |
| -0xE4 | -228 | _LVOFreeEntry | Free memory entries |
| -0xEA | -234 | _LVOInsert | Insert node into list |
| -0xF0 | -240 | _LVOAddHead | Add node to head of list |
| -0xF6 | -246 | _LVOAddTail | Add node to tail of list |
| -0xFC | -252 | _LVORemove | Remove node from list |
| -0x102 | -258 | _LVORemHead | Remove head of list |
| -0x108 | -264 | _LVORemTail | Remove tail of list |
| -0x10E | -270 | _LVOEnqueue | Insert node by priority |
| -0x114 | -276 | _LVOFindName | Find named node in list |
| -0x11A | -282 | _LVOAddTask | Add task to system |
| -0x120 | -288 | _LVORemTask | Remove task |
| -0x126 | -294 | _LVOFindTask | Find task by name |
| -0x12C | -300 | _LVOSetTaskPri | Set task priority |
| -0x132 | -306 | _LVOSetSignal | Set signal bits |
| -0x138 | -312 | _LVOSetExcept | Set exception bits |
| -0x13E | -318 | _LVOWait | Wait for signal |
| -0x144 | -324 | _LVOSignal | Signal a task |
| -0x14A | -330 | _LVOAllocSignal |  |
| -0x150 | -336 | _LVOFreeSignal |  |
| -0x156 | -342 | _LVOAllocTrap |  |
| -0x15C | -348 | _LVOFreeTrap |  |
| -0x162 | -354 | _LVOAddPort | Add message port |
| -0x168 | -360 | _LVORemPort | Remove message port |
| -0x16E | -366 | _LVOPutMsg | Send message to port |
| -0x174 | -372 | _LVOGetMsg | Get message from port |
| -0x17A | -378 | _LVOReplyMsg | Reply to a message |
| -0x180 | -384 | _LVOWaitPort | Wait for message at port |
| -0x186 | -390 | _LVOFindPort | Find message port by name |
| -0x18C | -396 | _LVOAddLibrary | Add library to system |
| -0x192 | -402 | _LVORemLibrary | Remove library |
| -0x198 | -408 | _LVOOldOpenLibrary | Open library (old, no version check) |
| -0x19E | -414 | _LVOCloseLibrary | Close library |
| -0x1A4 | -420 | _LVOSetFunction | Replace library function |
| -0x1AA | -426 | _LVOSumLibrary | Checksum a library |
| -0x1B0 | -432 | _LVOAddDevice | Add device to system |
| -0x1B6 | -438 | _LVORemDevice | Remove device |
| -0x1BC | -444 | _LVOOpenDevice | Open a device |
| -0x1C2 | -450 | _LVOCloseDevice | Close a device |
| -0x1C8 | -456 | _LVODoIO | Perform I/O synchronously |
| -0x1CE | -462 | _LVOSendIO | Send I/O request async |
| -0x1D4 | -468 | _LVOCheckIO | Check I/O status |
| -0x1DA | -474 | _LVOWaitIO | Wait for I/O completion |
| -0x1E0 | -480 | _LVOAbortIO | Abort I/O request |
| -0x1E6 | -486 | _LVOAddResource | Add resource to system |
| -0x1EC | -492 | _LVORemResource | Remove resource |
| -0x1F2 | -498 | _LVOOpenResource | Open a resource |
| -0x1FE | -510 | _LVORawMayGetChar |  |
| -0x204 | -516 | _LVORawPutChar |  |
| -0x20A | -522 | _LVORawDoFmt | Format string (printf-like) |
| -0x210 | -528 | _LVOGetCC | Get condition codes |
| -0x216 | -534 | _LVOTypeOfMem | Query memory type |
| -0x21C | -540 | _LVOProcure | Bid for a semaphore |
| -0x222 | -546 | _LVOVacate | Release a procured semaphore |
| -0x228 | -552 | _LVOOpenLibrary | Open library with version check |
| -0x22E | -558 | _LVOInitSemaphore | Initialize semaphore |
| -0x234 | -564 | _LVOObtainSemaphore | Obtain semaphore |
| -0x23A | -570 | _LVOReleaseSemaphore | Release semaphore |
| -0x240 | -576 | _LVOAttemptSemaphore | Try to obtain semaphore |
| -0x246 | -582 | _LVOObtainSemaphoreList | Obtain semaphore list |
| -0x24C | -588 | _LVOReleaseSemaphoreList | Release semaphore list |
| -0x252 | -594 | _LVOFindSemaphore | Find semaphore by name |
| -0x258 | -600 | _LVOAddSemaphore | Add semaphore to system |
| -0x25E | -606 | _LVORemSemaphore | Remove semaphore |
| -0x264 | -612 | _LVOSumKickData | Checksum kick data |
| -0x26A | -618 | _LVOAddMemList | Add memory to free list |
| -0x270 | -624 | _LVOCopyMem | Copy memory |
| -0x276 | -630 | _LVOCopyMemQuick | Copy aligned memory (fast) |
| -0x27C | -636 | _LVOCacheClearU | Clear all caches |
| -0x282 | -642 | _LVOCacheClearE | Clear specific cache lines |
| -0x288 | -648 | _LVOCacheControl | Control cache behavior |
| -0x28E | -654 | _LVOCreateIORequest | Create I/O request |
| -0x294 | -660 | _LVODeleteIORequest | Delete I/O request |
| -0x29A | -666 | _LVOCreateMsgPort | Create message port |
| -0x2A0 | -672 | _LVODeleteMsgPort | Delete message port |
| -0x2A6 | -678 | _LVOObtainSemaphoreShared | Obtain shared semaphore |
| -0x2AC | -684 | _LVOAllocVec | Allocate tracked memory |
| -0x2B2 | -690 | _LVOFreeVec | Free tracked memory |
| -0x2B8 | -696 | _LVOCreatePool | Create memory pool |
| -0x2BE | -702 | _LVODeletePool | Delete memory pool |
| -0x2C4 | -708 | _LVOAllocPooled | Allocate from pool |
| -0x2CA | -714 | _LVOFreePooled | Free to pool |
| -0x2D0 | -720 | _LVOAttemptSemaphoreShared |  |
| -0x2D6 | -726 | _LVOColdReboot |  |
| -0x2DC | -732 | _LVOStackSwap |  |
| -0x2E2 | -738 | _LVOChildFree |  |
| -0x2E8 | -744 | _LVOChildOrphan |  |
| -0x2EE | -750 | _LVOChildStatus |  |
| -0x2F4 | -756 | _LVOChildWait |  |
| -0x2FA | -762 | _LVOCachePreDMA |  |
| -0x300 | -768 | _LVOCachePostDMA |  |
| -0x306 | -774 | _LVOAddMemHandler |  |
| -0x30C | -780 | _LVORemMemHandler |  |
| -0x312 | -786 | _LVOObtainQuickVector |  |
| -0x32A | -810 | _LVOTaggedOpenLibrary |  |
| -0x33C | -828 | _LVONewMinList |  |

---

## dos.library

| Offset | Decimal | LVO Name | Description |
|--------|---------|----------|-------------|
| -0x1E | -30 | _LVOOpen | Open a file |
| -0x24 | -36 | _LVOClose | Close a file |
| -0x2A | -42 | _LVORead | Read from file |
| -0x30 | -48 | _LVOWrite | Write to file |
| -0x36 | -54 | _LVOInput | Get input file handle |
| -0x3C | -60 | _LVOOutput | Get output file handle |
| -0x42 | -66 | _LVOSeek | Seek in file |
| -0x48 | -72 | _LVODeleteFile | Delete a file |
| -0x4E | -78 | _LVORename | Rename a file |
| -0x54 | -84 | _LVOLock | Lock a file/directory |
| -0x5A | -90 | _LVOUnLock | Unlock a file/directory |
| -0x60 | -96 | _LVODupLock | Duplicate a lock |
| -0x66 | -102 | _LVOExamine | Examine file info |
| -0x6C | -108 | _LVOExNext | Examine next entry |
| -0x72 | -114 | _LVOInfo | Get filesystem info |
| -0x78 | -120 | _LVOCreateDir | Create directory |
| -0x7E | -126 | _LVOCurrentDir | Set current directory |
| -0x84 | -132 | _LVOIoErr | Get last I/O error |
| -0x8A | -138 | _LVOCreateProc | Create a process |
| -0x90 | -144 | _LVOExit | Exit program |
| -0x96 | -150 | _LVOLoadSeg | Load an executable |
| -0x9C | -156 | _LVOUnLoadSeg | Unload a segment |
| -0xAE | -174 | _LVODeviceProc | Get device process |
| -0xB4 | -180 | _LVOSetComment | Set file comment |
| -0xBA | -186 | _LVOSetProtection | Set file protection |
| -0xC0 | -192 | _LVODateStamp | Get current date/time |
| -0xC6 | -198 | _LVODelay | Delay for ticks |
| -0xCC | -204 | _LVOWaitForChar |  |
| -0xD2 | -210 | _LVOParentDir |  |
| -0xD8 | -216 | _LVOIsInteractive |  |
| -0xDE | -222 | _LVOExecute | Execute a command |
| -0xE4 | -228 | _LVOAllocDosObject | Allocate DOS object |
| -0xEA | -234 | _LVOFreeDosObject | Free DOS object |
| -0xF0 | -240 | _LVODoPkt | Send DOS packet |
| -0xF6 | -246 | _LVOSendPkt | Send packet async |
| -0xFC | -252 | _LVOWaitPkt | Wait for packet |
| -0x102 | -258 | _LVOReplyPkt | Reply to packet |
| -0x108 | -264 | _LVOAbortPkt | Abort packet |
| -0x10E | -270 | _LVOLockRecord | Lock file record |
| -0x114 | -276 | _LVOLockRecords | Lock multiple records |
| -0x11A | -282 | _LVOUnLockRecord | Unlock file record |
| -0x120 | -288 | _LVOUnLockRecords | Unlock multiple records |
| -0x126 | -294 | _LVOSelectInput | Select input stream |
| -0x12C | -300 | _LVOSelectOutput | Select output stream |
| -0x132 | -306 | _LVOFGetC | Get character from file |
| -0x138 | -312 | _LVOFPutC | Put character to file |
| -0x13E | -318 | _LVOUnGetC |  |
| -0x144 | -324 | _LVOFRead | Read block from file |
| -0x14A | -330 | _LVOFWrite | Write block to file |
| -0x150 | -336 | _LVOFGets | Get string from file |
| -0x156 | -342 | _LVOFPuts | Put string to file |
| -0x15C | -348 | _LVOVFWritef | Formatted write |
| -0x162 | -354 | _LVOVFPrintf | Formatted print |
| -0x168 | -360 | _LVOFlush |  |
| -0x16E | -366 | _LVOSetVBuf | Set buffer mode |
| -0x174 | -372 | _LVODupLockFromFH |  |
| -0x17A | -378 | _LVOOpenFromLock |  |
| -0x180 | -384 | _LVOParentOfFH |  |
| -0x186 | -390 | _LVOExamineFH |  |
| -0x18C | -396 | _LVOSetFileDate |  |
| -0x192 | -402 | _LVONameFromLock |  |
| -0x198 | -408 | _LVONameFromFH |  |
| -0x19E | -414 | _LVOSplitName |  |
| -0x1A4 | -420 | _LVOSameLock |  |
| -0x1AA | -426 | _LVOSetMode |  |
| -0x1B0 | -432 | _LVOExAll |  |
| -0x1B6 | -438 | _LVOReadLink |  |
| -0x1BC | -444 | _LVOMakeLink |  |
| -0x1C2 | -450 | _LVOChangeMode |  |
| -0x1C8 | -456 | _LVOSetFileSize |  |
| -0x1CE | -462 | _LVOSetIoErr |  |
| -0x1D4 | -468 | _LVOFault |  |
| -0x1DA | -474 | _LVOPrintFault | Print error message |
| -0x1E0 | -480 | _LVOErrorReport | Report error |
| -0x1EC | -492 | _LVOCli |  |
| -0x1F2 | -498 | _LVOCreateNewProc |  |
| -0x1F8 | -504 | _LVORunCommand |  |
| -0x1FE | -510 | _LVOGetConsoleTask |  |
| -0x204 | -516 | _LVOSetConsoleTask |  |
| -0x20A | -522 | _LVOGetFileSysTask |  |
| -0x210 | -528 | _LVOSetFileSysTask |  |
| -0x216 | -534 | _LVOGetArgStr |  |
| -0x21C | -540 | _LVOSetArgStr |  |
| -0x222 | -546 | _LVOFindCliProc |  |
| -0x228 | -552 | _LVOMaxCli |  |
| -0x22E | -558 | _LVOSetCurrentDirName |  |
| -0x234 | -564 | _LVOGetCurrentDirName |  |
| -0x23A | -570 | _LVOSetProgramName |  |
| -0x240 | -576 | _LVOGetProgramName |  |
| -0x246 | -582 | _LVOSetPrompt |  |
| -0x24C | -588 | _LVOGetPrompt |  |
| -0x252 | -594 | _LVOSetProgramDir |  |
| -0x258 | -600 | _LVOGetProgramDir |  |
| -0x25E | -606 | _LVOSystemTagList | Execute command with tags |
| -0x264 | -612 | _LVOAssignLock | Create assignment |
| -0x26A | -618 | _LVOAssignLate | Create late assignment |
| -0x270 | -624 | _LVOAssignPath |  |
| -0x276 | -630 | _LVOAssignAdd |  |
| -0x27C | -636 | _LVORemAssignList |  |
| -0x282 | -642 | _LVOGetDeviceProc |  |
| -0x288 | -648 | _LVOFreeDeviceProc |  |
| -0x28E | -654 | _LVOLockDosList |  |
| -0x294 | -660 | _LVOUnLockDosList |  |
| -0x29A | -666 | _LVOAttemptLockDosList |  |
| -0x2A0 | -672 | _LVORemDosEntry |  |
| -0x2A6 | -678 | _LVOAddDosEntry |  |
| -0x2AC | -684 | _LVOFindDosEntry |  |
| -0x2B2 | -690 | _LVONextDosEntry |  |
| -0x2B8 | -696 | _LVOMakeDosEntry |  |
| -0x2BE | -702 | _LVOFreeDosEntry |  |
| -0x2C4 | -708 | _LVOIsFileSystem |  |
| -0x2CA | -714 | _LVOFormat |  |
| -0x2D0 | -720 | _LVORelabel |  |
| -0x2D6 | -726 | _LVOInhibit |  |
| -0x2DC | -732 | _LVOAddBuffers |  |
| -0x2E2 | -738 | _LVOCompareDates |  |
| -0x2E8 | -744 | _LVODateToStr |  |
| -0x2EE | -750 | _LVOStrToDate |  |
| -0x2F4 | -756 | _LVOInternalLoadSeg |  |
| -0x2FA | -762 | _LVOInternalUnLoadSeg |  |
| -0x300 | -768 | _LVONewLoadSeg |  |
| -0x306 | -774 | _LVOAddSegment |  |
| -0x30C | -780 | _LVOFindSegment |  |
| -0x312 | -786 | _LVORemSegment |  |
| -0x318 | -792 | _LVOCheckSignal |  |
| -0x31E | -798 | _LVOReadArgs | Parse command line arguments |
| -0x324 | -804 | _LVOFindArg |  |
| -0x32A | -810 | _LVOReadItem |  |
| -0x330 | -816 | _LVOStrToLong |  |
| -0x336 | -822 | _LVOMatchFirst |  |
| -0x33C | -828 | _LVOMatchNext |  |
| -0x342 | -834 | _LVOMatchEnd |  |
| -0x348 | -840 | _LVOParsePattern |  |
| -0x34E | -846 | _LVOMatchPattern |  |
| -0x35A | -858 | _LVOFreeArgs | Free parsed arguments |
| -0x366 | -870 | _LVOFilePart | Get filename from path |
| -0x36C | -876 | _LVOPathPart | Get path from full path |
| -0x372 | -882 | _LVOAddPart | Combine path components |
| -0x378 | -888 | _LVOStartNotify |  |
| -0x37E | -894 | _LVOEndNotify |  |
| -0x384 | -900 | _LVOSetVar |  |
| -0x38A | -906 | _LVOGetVar |  |
| -0x390 | -912 | _LVODeleteVar |  |
| -0x396 | -918 | _LVOFindVar |  |
| -0x39C | -924 | _LVOCliInit |  |
| -0x3A2 | -930 | _LVOCliInitNewcli |  |
| -0x3A8 | -936 | _LVOCliInitRun |  |
| -0x3AE | -942 | _LVOWriteChars |  |
| -0x3B4 | -948 | _LVOPutStr |  |
| -0x3BA | -954 | _LVOVPrintf |  |
| -0x3C6 | -966 | _LVOParsePatternNoCase | Parse pattern (case insensitive) |
| -0x3CC | -972 | _LVOMatchPatternNoCase | Match pattern (case insensitive) |
| -0x3D2 | -978 | _LVODosGetString |  |
| -0x3D8 | -984 | _LVOSameDevice |  |
| -0x3DE | -990 | _LVOExAllEnd |  |
| -0x3E4 | -996 | _LVOSetOwner |  |
| -0x3F6 | -1014 | _LVOVolumeRequestHook |  |
| -0x402 | -1026 | _LVOGetCurrentDir |  |

---

## intuition.library

| Offset | Decimal | LVO Name | Description |
|--------|---------|----------|-------------|
| -0x1E | -30 | _LVOOpenIntuition | Open Intuition (private) |
| -0x24 | -36 | _LVOIntuition | Process IntuiMessage (private) |
| -0x2A | -42 | _LVOAddGadget | Add gadget to window |
| -0x30 | -48 | _LVOClearDMRequest | Clear DM requester |
| -0x36 | -54 | _LVOClearMenuStrip | Remove menu from window |
| -0x3C | -60 | _LVOClearPointer | Reset window pointer |
| -0x42 | -66 | _LVOCloseScreen | Close a screen |
| -0x48 | -72 | _LVOCloseWindow | Close a window |
| -0x4E | -78 | _LVOCloseWorkBench | Close Workbench screen |
| -0x54 | -84 | _LVOCurrentTime | Get current time |
| -0x5A | -90 | _LVODisplayAlert | Display alert |
| -0x60 | -96 | _LVODisplayBeep | Flash screen |
| -0x66 | -102 | _LVODoubleClick | Test double-click timing |
| -0x6C | -108 | _LVODrawBorder | Draw border |
| -0x72 | -114 | _LVODrawImage | Draw image |
| -0x78 | -120 | _LVOEndRequest | End requester |
| -0x7E | -126 | _LVOGetDefPrefs | Get default preferences |
| -0x84 | -132 | _LVOGetPrefs | Get preferences |
| -0x8A | -138 | _LVOInitRequester | Initialize requester |
| -0x90 | -144 | _LVOItemAddress | Get menu item address |
| -0x96 | -150 | _LVOModifyIDCMP | Change window IDCMP flags |
| -0x9C | -156 | _LVOModifyProp | Modify proportional gadget |
| -0xA2 | -162 | _LVOMoveScreen | Move screen |
| -0xA8 | -168 | _LVOMoveWindow | Move window |
| -0xAE | -174 | _LVOOffGadget | Disable gadget |
| -0xB4 | -180 | _LVOOffMenu | Disable menu item |
| -0xBA | -186 | _LVOOnGadget | Enable gadget |
| -0xC0 | -192 | _LVOOnMenu | Enable menu item |
| -0xC6 | -198 | _LVOOpenScreen | Open a screen |
| -0xCC | -204 | _LVOOpenWindow | Open a window |
| -0xD2 | -210 | _LVOOpenWorkBench | Open Workbench screen |
| -0xD8 | -216 | _LVOPrintIText |  |
| -0xDE | -222 | _LVORefreshGadgets | Refresh gadget display |
| -0xE4 | -228 | _LVORemoveGadget | Remove gadget |
| -0xEA | -234 | _LVOReportMouse | Enable mouse reporting |
| -0xF0 | -240 | _LVORequest | Display requester |
| -0xF6 | -246 | _LVOScreenToBack | Send screen to back |
| -0xFC | -252 | _LVOScreenToFront | Bring screen to front |
| -0x102 | -258 | _LVOSetDMRequest | Set DM requester |
| -0x108 | -264 | _LVOSetMenuStrip | Attach menu to window |
| -0x10E | -270 | _LVOSetPointer | Set window pointer |
| -0x114 | -276 | _LVOSetWindowTitles | Set window titles |
| -0x11A | -282 | _LVOShowTitle | Show/hide screen title |
| -0x120 | -288 | _LVOSizeWindow | Resize window |
| -0x126 | -294 | _LVOViewAddress | Get View address |
| -0x12C | -300 | _LVOViewPortAddress | Get ViewPort address |
| -0x132 | -306 | _LVOWindowToBack | Send window to back |
| -0x138 | -312 | _LVOWindowToFront | Bring window to front |
| -0x13E | -318 | _LVOWindowLimits | Set window size limits |
| -0x144 | -324 | _LVOSetPrefs |  |
| -0x14A | -330 | _LVOIntuiTextLength |  |
| -0x150 | -336 | _LVOWBenchToBack |  |
| -0x156 | -342 | _LVOWBenchToFront |  |
| -0x15C | -348 | _LVOAutoRequest | Auto requester |
| -0x162 | -354 | _LVOBeginRefresh | Begin optimized refresh |
| -0x168 | -360 | _LVOBuildSysRequest | Build system requester |
| -0x16E | -366 | _LVOEndRefresh | End optimized refresh |
| -0x174 | -372 | _LVOFreeSysRequest | Free system requester |
| -0x17A | -378 | _LVOMakeScreen | Remake screen display |
| -0x180 | -384 | _LVORemakeDisplay | Remake entire display |
| -0x186 | -390 | _LVORethinkDisplay | Rethink display layout |
| -0x18C | -396 | _LVOAllocRemember |  |
| -0x192 | -402 | _LVOAlohaWorkbench |  |
| -0x198 | -408 | _LVOFreeRemember |  |
| -0x19E | -414 | _LVOLockIBase |  |
| -0x1A4 | -420 | _LVOUnlockIBase |  |
| -0x1AA | -426 | _LVOGetScreenData |  |
| -0x1B0 | -432 | _LVORefreshGList |  |
| -0x1B6 | -438 | _LVOAddGList |  |
| -0x1BC | -444 | _LVORemoveGList |  |
| -0x1C2 | -450 | _LVOActivateWindow |  |
| -0x1C8 | -456 | _LVORefreshWindowFrame |  |
| -0x1CE | -462 | _LVOActivateGadget |  |
| -0x1D4 | -468 | _LVONewModifyProp |  |
| -0x1DA | -474 | _LVOQueryOverscan |  |
| -0x1E0 | -480 | _LVOMoveWindowInFrontOf |  |
| -0x1E6 | -486 | _LVOChangeWindowBox |  |
| -0x1EC | -492 | _LVOSetEditHook |  |
| -0x1F2 | -498 | _LVOSetMouseQueue |  |
| -0x1F8 | -504 | _LVOZipWindow |  |
| -0x1FE | -510 | _LVOLockPubScreen |  |
| -0x204 | -516 | _LVOUnlockPubScreen |  |
| -0x20A | -522 | _LVOLockPubScreenList |  |
| -0x210 | -528 | _LVOUnlockPubScreenList |  |
| -0x216 | -534 | _LVONextPubScreen |  |
| -0x21C | -540 | _LVOSetDefaultPubScreen |  |
| -0x222 | -546 | _LVOSetPubScreenModes |  |
| -0x228 | -552 | _LVOPubScreenStatus |  |
| -0x22E | -558 | _LVOObtainGIRPort |  |
| -0x234 | -564 | _LVOReleaseGIRPort |  |
| -0x23A | -570 | _LVOGadgetMouse |  |
| -0x246 | -582 | _LVOGetDefaultPubScreen |  |
| -0x24C | -588 | _LVOEasyRequestArgs | Easy requester |
| -0x252 | -594 | _LVOBuildEasyRequestArgs | Build easy requester |
| -0x258 | -600 | _LVOSysReqHandler |  |
| -0x25E | -606 | _LVOOpenWindowTagList |  |
| -0x264 | -612 | _LVOOpenScreenTagList |  |
| -0x26A | -618 | _LVODrawImageState |  |
| -0x270 | -624 | _LVOPointInImage |  |
| -0x276 | -630 | _LVOEraseImage |  |
| -0x27C | -636 | _LVONewObjectA |  |
| -0x282 | -642 | _LVODisposeObject |  |
| -0x288 | -648 | _LVOSetAttrsA |  |
| -0x28E | -654 | _LVOGetAttr |  |
| -0x294 | -660 | _LVOSetGadgetAttrsA |  |
| -0x29A | -666 | _LVONextObject |  |
| -0x2A6 | -678 | _LVOMakeClass |  |
| -0x2AC | -684 | _LVOAddClass |  |
| -0x2B2 | -690 | _LVOGetScreenDrawInfo |  |
| -0x2B8 | -696 | _LVOFreeScreenDrawInfo |  |
| -0x2BE | -702 | _LVOResetMenuStrip |  |
| -0x2C4 | -708 | _LVORemoveClass |  |
| -0x2CA | -714 | _LVOFreeClass |  |
| -0x300 | -768 | _LVOAllocScreenBuffer |  |
| -0x306 | -774 | _LVOFreeScreenBuffer |  |
| -0x30C | -780 | _LVOChangeScreenBuffer |  |
| -0x312 | -786 | _LVOScreenDepth |  |
| -0x318 | -792 | _LVOScreenPosition |  |
| -0x31E | -798 | _LVOScrollWindowRaster |  |
| -0x324 | -804 | _LVOLendMenus |  |
| -0x32A | -810 | _LVODoGadgetMethodA |  |
| -0x330 | -816 | _LVOSetWindowPointerA |  |
| -0x336 | -822 | _LVOTimedDisplayAlert |  |
| -0x33C | -828 | _LVOHelpControl |  |
| -0x342 | -834 | _LVOShowWindow |  |
| -0x348 | -840 | _LVOHideWindow |  |

---

## graphics.library

| Offset | Decimal | LVO Name | Description |
|--------|---------|----------|-------------|
| -0x1E | -30 | _LVOBltBitMap | Blit bitmap |
| -0x24 | -36 | _LVOBltTemplate | Blit template |
| -0x2A | -42 | _LVOClearEOL | Clear to end of line |
| -0x30 | -48 | _LVOClearScreen | Clear screen |
| -0x36 | -54 | _LVOTextLength | Get text width |
| -0x3C | -60 | _LVOText | Render text |
| -0x42 | -66 | _LVOSetFont | Set rastport font |
| -0x48 | -72 | _LVOOpenFont | Open font |
| -0x4E | -78 | _LVOCloseFont | Close font |
| -0x54 | -84 | _LVOAskSoftStyle | Query soft style |
| -0x5A | -90 | _LVOSetSoftStyle | Set soft style |
| -0x60 | -96 | _LVOAddBob |  |
| -0x66 | -102 | _LVOAddVSprite |  |
| -0x6C | -108 | _LVODoCollision |  |
| -0x72 | -114 | _LVODrawGList |  |
| -0x78 | -120 | _LVOInitGels |  |
| -0x7E | -126 | _LVOInitMasks |  |
| -0x84 | -132 | _LVORemIBob |  |
| -0x8A | -138 | _LVORemVSprite |  |
| -0x90 | -144 | _LVOSetCollision |  |
| -0x96 | -150 | _LVOSortGList |  |
| -0x9C | -156 | _LVOAddAnimOb |  |
| -0xA2 | -162 | _LVOAnimate |  |
| -0xA8 | -168 | _LVOGetGBuffers |  |
| -0xAE | -174 | _LVOInitGMasks |  |
| -0xB4 | -180 | _LVODrawEllipse |  |
| -0xBA | -186 | _LVOAreaEllipse |  |
| -0xC0 | -192 | _LVOLoadRGB4 | Load color table (4-bit) |
| -0xC6 | -198 | _LVOInitRastPort | Initialize RastPort |
| -0xCC | -204 | _LVOInitVPort | Initialize ViewPort |
| -0xD2 | -210 | _LVOMrgCop | Merge copper lists |
| -0xD8 | -216 | _LVOMakeVPort | Construct ViewPort |
| -0xDE | -222 | _LVOLoadView | Load View into display |
| -0xE4 | -228 | _LVOWaitBlit | Wait for blitter |
| -0xEA | -234 | _LVOSetRast | Fill entire rastport |
| -0xF0 | -240 | _LVOMove | Move draw position |
| -0xF6 | -246 | _LVODraw | Draw line |
| -0xFC | -252 | _LVOAreaMove | Area move |
| -0x102 | -258 | _LVOAreaDraw | Area draw |
| -0x108 | -264 | _LVOAreaEnd | End area fill |
| -0x10E | -270 | _LVOWaitTOF |  |
| -0x114 | -276 | _LVOQBlit |  |
| -0x11A | -282 | _LVOInitArea |  |
| -0x120 | -288 | _LVOSetRGB4 | Set color (4-bit) |
| -0x126 | -294 | _LVOQBSBlit | Queue blitter operation |
| -0x12C | -300 | _LVOBltClear | Clear with blitter |
| -0x132 | -306 | _LVORectFill | Fill rectangle |
| -0x138 | -312 | _LVOBltPattern | Blit pattern |
| -0x13E | -318 | _LVOReadPixel | Read pixel |
| -0x144 | -324 | _LVOWritePixel | Write pixel |
| -0x14A | -330 | _LVOFlood | Flood fill |
| -0x150 | -336 | _LVOPolyDraw | Draw polygon |
| -0x156 | -342 | _LVOSetAPen | Set area pen (foreground) |
| -0x15C | -348 | _LVOSetBPen | Set background pen |
| -0x162 | -354 | _LVOSetDrMd | Set draw mode |
| -0x168 | -360 | _LVOInitView | Initialize View |
| -0x16E | -366 | _LVOCBump |  |
| -0x174 | -372 | _LVOCMove |  |
| -0x17A | -378 | _LVOCWait |  |
| -0x180 | -384 | _LVOVBeamPos |  |
| -0x186 | -390 | _LVOInitBitMap | Initialize BitMap |
| -0x18C | -396 | _LVOScrollRaster | Scroll raster area |
| -0x192 | -402 | _LVOWaitBOVP | Wait for ViewPort BOV |
| -0x198 | -408 | _LVOGetSprite |  |
| -0x19E | -414 | _LVOFreeSprite |  |
| -0x1A4 | -420 | _LVOChangeSprite |  |
| -0x1AA | -426 | _LVOMoveSprite |  |
| -0x1B0 | -432 | _LVOLockLayerRom |  |
| -0x1B6 | -438 | _LVOUnlockLayerRom |  |
| -0x1BC | -444 | _LVOSyncSBitMap |  |
| -0x1C2 | -450 | _LVOCopySBitMap |  |
| -0x1C8 | -456 | _LVOOwnBlitter | Own blitter exclusively |
| -0x1CE | -462 | _LVODisownBlitter | Release blitter |
| -0x1D4 | -468 | _LVOInitTmpRas |  |
| -0x1DA | -474 | _LVOAskFont |  |
| -0x1E0 | -480 | _LVOAddFont |  |
| -0x1E6 | -486 | _LVORemFont |  |
| -0x1EC | -492 | _LVOAllocRaster | Allocate raster memory |
| -0x1F2 | -498 | _LVOFreeRaster | Free raster memory |
| -0x1F8 | -504 | _LVOAndRectRegion |  |
| -0x1FE | -510 | _LVOOrRectRegion |  |
| -0x204 | -516 | _LVONewRegion |  |
| -0x20A | -522 | _LVOClearRectRegion |  |
| -0x210 | -528 | _LVOClearRegion |  |
| -0x216 | -534 | _LVODisposeRegion |  |
| -0x21C | -540 | _LVOFreeVPortCopLists |  |
| -0x222 | -546 | _LVOFreeCopList |  |
| -0x228 | -552 | _LVOClipBlit |  |
| -0x22E | -558 | _LVOXorRectRegion |  |
| -0x234 | -564 | _LVOFreeCprList |  |
| -0x23A | -570 | _LVOGetColorMap |  |
| -0x240 | -576 | _LVOFreeColorMap |  |
| -0x246 | -582 | _LVOGetRGB4 |  |
| -0x24C | -588 | _LVOScrollVPort |  |
| -0x252 | -594 | _LVOUCopperListInit |  |
| -0x258 | -600 | _LVOFreeGBuffers |  |
| -0x25E | -606 | _LVOBltBitMapRastPort | Blit bitmap to rastport |
| -0x264 | -612 | _LVOOrRegionRegion |  |
| -0x26A | -618 | _LVOXorRegionRegion |  |
| -0x270 | -624 | _LVOAndRegionRegion |  |
| -0x276 | -630 | _LVOSetRGB4CM |  |
| -0x27C | -636 | _LVOBltMaskBitMapRastPort |  |
| -0x28E | -654 | _LVOAttemptLockLayerRom |  |
| -0x294 | -660 | _LVOGfxNew |  |
| -0x29A | -666 | _LVOGfxFree |  |
| -0x2A0 | -672 | _LVOGfxAssociate |  |
| -0x2A6 | -678 | _LVOBitMapScale |  |
| -0x2AC | -684 | _LVOScalerDiv |  |
| -0x2B2 | -690 | _LVOTextExtent |  |
| -0x2B8 | -696 | _LVOTextFit |  |
| -0x2BE | -702 | _LVOGfxLookUp |  |
| -0x2C4 | -708 | _LVOVideoControl |  |
| -0x2CA | -714 | _LVOOpenMonitor |  |
| -0x2D0 | -720 | _LVOCloseMonitor |  |
| -0x2D6 | -726 | _LVOFindDisplayInfo |  |
| -0x2DC | -732 | _LVONextDisplayInfo |  |
| -0x2F4 | -756 | _LVOGetDisplayInfoData |  |
| -0x2FA | -762 | _LVOFontExtent |  |
| -0x300 | -768 | _LVOReadPixelLine8 |  |
| -0x306 | -774 | _LVOWritePixelLine8 |  |
| -0x30C | -780 | _LVOReadPixelArray8 |  |
| -0x312 | -786 | _LVOWritePixelArray8 |  |
| -0x318 | -792 | _LVOGetVPModeID |  |
| -0x31E | -798 | _LVOModeNotAvailable |  |
| -0x324 | -804 | _LVOWeighTAMatch |  |
| -0x32A | -810 | _LVOEraseRect |  |
| -0x330 | -816 | _LVOExtendFont |  |
| -0x336 | -822 | _LVOStripFont |  |
| -0x33C | -828 | _LVOCalcIVG |  |
| -0x342 | -834 | _LVOAttachPalExtra |  |
| -0x348 | -840 | _LVOObtainBestPenA |  |
| -0x354 | -852 | _LVOSetRGB32 |  |
| -0x35A | -858 | _LVOGetAPen |  |
| -0x360 | -864 | _LVOGetBPen |  |
| -0x366 | -870 | _LVOGetDrMd |  |
| -0x36C | -876 | _LVOGetOutlinePen |  |
| -0x372 | -882 | _LVOLoadRGB32 |  |
| -0x378 | -888 | _LVOSetChipRev |  |
| -0x37E | -894 | _LVOSetABPenDrMd |  |
| -0x384 | -900 | _LVOGetRGB32 |  |
| -0x396 | -918 | _LVOAllocBitMap | Allocate BitMap |
| -0x39C | -924 | _LVOFreeBitMap | Free BitMap |
| -0x3A2 | -930 | _LVOGetExtSpriteA |  |
| -0x3A8 | -936 | _LVOCoerceMode |  |
| -0x3AE | -942 | _LVOChangeVPBitMap |  |
| -0x3B4 | -948 | _LVOReleasePen |  |
| -0x3BA | -954 | _LVOObtainPen |  |
| -0x3C0 | -960 | _LVOGetBitMapAttr |  |
| -0x3C6 | -966 | _LVOAllocDBufInfo |  |
| -0x3CC | -972 | _LVOFreeDBufInfo |  |
| -0x3D2 | -978 | _LVOSetOutlinePen |  |
| -0x3D8 | -984 | _LVOSetWriteMask |  |
| -0x3DE | -990 | _LVOSetMaxPen |  |
| -0x3E4 | -996 | _LVOSetRGB32CM |  |
| -0x3EA | -1002 | _LVOScrollRasterBF |  |
| -0x3F0 | -1008 | _LVOFindColor |  |
| -0x3FC | -1020 | _LVOAllocSpriteDataA |  |
| -0x402 | -1026 | _LVOChangeExtSpriteA |  |
| -0x408 | -1032 | _LVOFreeSpriteData |  |
| -0x40E | -1038 | _LVOSetRPAttrsA |  |
| -0x414 | -1044 | _LVOGetRPAttrsA |  |
| -0x41A | -1050 | _LVOBestModeIDA |  |
| -0x420 | -1056 | _LVOWriteChunkyPixels |  |

---

## Notes for Implementation

- LVO offsets are always **negative** and multiples of 6 (each jump table entry is 6 bytes: JMP instruction)
- The tables above follow the vector order in the `.fd` (function definition) files. Private and reserved slots are left out. To add a library, start at its `##bias` and count 6 per entry, **including private entries**; each later `##bias` line confirms the count
- An earlier version of these tables was wrong from exec -318, dos -168, graphics -198 and intuition -252 onwards, because slots had been skipped
- `symbols/amiga.rs` also has gadtools, utility, layers, icon, workbench, asl, diskfont, expansion, iffparse, datatypes, keymap, locale, the math libraries, `console.device`, `input.device`, `timer.device` and the CIA resources. They come from the same source and are not repeated here. The exception is expansion, whose `.fd` file in amitools lists the functions alphabetically from -96 and leaves out `AddDosNode`; its order comes from AROS (`rom/expansion/expansion.conf`)
- Every library has `Open` (-6), `Close` (-12) and `Expunge` (-18). Devices add `BeginIO` (-30) and `AbortIO` (-36). Resources have none of these

---

## References

- `.fd` files, from the Amiga NDK or [amitools](https://github.com/cnvogelg/amitools/tree/main/amitools/data/fd)
- [resrc4 LVO tables](https://github.com/rolsen74/resrc4)
- [Amiga Developer Docs](http://amigadev.elowar.com/)
