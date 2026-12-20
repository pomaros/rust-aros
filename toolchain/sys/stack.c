/*
    Copyright (C) 2026 John KNIPPER <code@jkn.me>.
    SPDX-License-Identifier: MIT

    Stack bounds and stack switching for Rust crates that grow the stack
    (stacker) or run coroutines on stacks of their own (wasmtime fibers).
    An exec task's stack is tc_SPLower..tc_SPUpper, and the kernel suspends
    a task whose stack pointer is outside that range at a task switch, so a
    new stack is entered with NewStackSwap(), which moves the bounds along
    and restores them on return, or, for a switch that is no call, between
    aros_rs_stack_switch_begin() and aros_rs_stack_switch_end().
*/
#include <exec/tasks.h>
#include <proto/exec.h>
#include <stddef.h>

void *aros_rs_stack_lower(void)
{
    return FindTask(NULL)->tc_SPLower;
}

void aros_rs_call_on_stack(void *lower, size_t size, void (*entry)(void *), void *arg)
{
    struct StackSwapStruct sss;
    struct StackSwapArgs args = {{ (IPTR)arg }};

    sss.stk_Lower = lower;
    sss.stk_Upper = (UBYTE *)lower + size;
    sss.stk_Pointer = sss.stk_Upper;
    NewStackSwap(&sss, (APTR)entry, &args);
}

/* A stack switch that is not a call (a coroutine resuming or suspending):
   disables task switching and exchanges the task's stack bounds with
   bounds[0] (lower) and bounds[1] (upper). The caller then moves its stack
   pointer to the other stack, where aros_rs_stack_switch_end() enables task
   switching again, so the scheduler never sees the stack pointer outside the
   bounds. Both sides of a coroutine keep one pair and exchange with it: it
   always holds the bounds of the stack that is not running. Disable() and
   Enable() nest per task, which stays the same across the switch. */
void aros_rs_stack_switch_begin(void *bounds[2])
{
    struct Task *me = FindTask(NULL);
    void *lower, *upper;

    Disable();
    lower = me->tc_SPLower;
    upper = me->tc_SPUpper;
    me->tc_SPLower = bounds[0];
    me->tc_SPUpper = bounds[1];
    bounds[0] = lower;
    bounds[1] = upper;
}

void aros_rs_stack_switch_end(void)
{
    Enable();
}
