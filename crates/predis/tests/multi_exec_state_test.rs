//! Port of tests/Predis/Transaction/MultiExecStateTest.php.
//!
//! Upstream: predis/predis tests/Predis/Transaction/MultiExecStateTest.php

use php2rs_predis_predis::transaction::MultiExecState;

#[test]
fn testFlagsValues() {
    assert_eq!(1, MultiExecState::INITIALIZED);
    assert_eq!(2, MultiExecState::INSIDEBLOCK);
    assert_eq!(4, MultiExecState::DISCARDED);
    assert_eq!(8, MultiExecState::CAS);
    assert_eq!(16, MultiExecState::WATCH);
}

#[test]
fn testStateConstructorStartsWithResetState() {
    let state = MultiExecState::new();

    assert_eq!(0, state.get());
    assert!(state.is_reset());
}

#[test]
fn testCanCheckOneOrMoreStateFlags() {
    let flags = MultiExecState::INITIALIZED | MultiExecState::CAS;
    let mut state = MultiExecState::new();
    state.set(flags);

    assert_eq!(flags, state.get());

    assert!(!state.check(MultiExecState::INSIDEBLOCK));
    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(state.check(MultiExecState::CAS));

    assert!(state.check(flags));
    assert!(!state.check(flags | MultiExecState::INSIDEBLOCK));
}

#[test]
fn testSettingAndGettingWholeFlags() {
    let flags = MultiExecState::INITIALIZED | MultiExecState::CAS;
    let mut state = MultiExecState::new();
    state.set(flags);

    assert!(!state.check(MultiExecState::INSIDEBLOCK));
    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(state.check(MultiExecState::CAS));
    assert_eq!(flags, state.get());
}

#[test]
fn testCanFlagSingleStates() {
    let flags = MultiExecState::INITIALIZED | MultiExecState::CAS;
    let mut state = MultiExecState::new();

    state.flag(MultiExecState::INITIALIZED);
    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(!state.check(MultiExecState::CAS));

    state.flag(MultiExecState::CAS);
    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(state.check(MultiExecState::CAS));

    assert_eq!(flags, state.get());
}

#[test]
fn testCanUnflagSingleStates() {
    let mut state = MultiExecState::new();
    state.set(MultiExecState::INITIALIZED | MultiExecState::CAS);

    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(state.check(MultiExecState::CAS));

    state.unflag(MultiExecState::CAS);
    assert!(state.check(MultiExecState::INITIALIZED));
    assert!(!state.check(MultiExecState::CAS));

    state.unflag(MultiExecState::INITIALIZED);
    assert!(!state.check(MultiExecState::INITIALIZED));
    assert!(!state.check(MultiExecState::CAS));

    assert!(state.is_reset());
}

#[test]
fn testIsInitializedMethod() {
    let mut state = MultiExecState::new();

    assert!(!state.is_initialized());

    state.set(MultiExecState::INITIALIZED);
    assert!(state.is_initialized());
}

#[test]
fn testIsExecuting() {
    let mut state = MultiExecState::new();

    assert!(!state.is_executing());

    state.set(MultiExecState::INSIDEBLOCK);
    assert!(state.is_executing());
}

#[test]
fn testIsCAS() {
    let mut state = MultiExecState::new();

    assert!(!state.is_cas());

    state.set(MultiExecState::CAS);
    assert!(state.is_cas());
}

#[test]
fn testIsWatchAllowed() {
    let mut state = MultiExecState::new();

    assert!(!state.is_watch_allowed());

    state.flag(MultiExecState::INITIALIZED);
    assert!(state.is_watch_allowed());

    state.flag(MultiExecState::CAS);
    assert!(!state.is_watch_allowed());

    state.unflag(MultiExecState::CAS);
    assert!(state.is_watch_allowed());
}

#[test]
fn testIsWatching() {
    let mut state = MultiExecState::new();

    assert!(!state.is_watching());

    state.set(MultiExecState::WATCH);
    assert!(state.is_watching());
}

#[test]
fn testIsDiscarded() {
    let mut state = MultiExecState::new();

    assert!(!state.is_discarded());

    state.set(MultiExecState::DISCARDED);
    assert!(state.is_discarded());
}

#[test]
fn testIsAborted() {
    let mut state = MultiExecState::new();
    assert!(!state.is_aborted());
    state.set(MultiExecState::ABORTED);
    assert!(state.is_aborted());
    assert!(!state.is_reset());
}
