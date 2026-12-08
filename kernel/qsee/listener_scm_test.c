#include <assert.h>
#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

typedef uint32_t u32;
typedef uint64_t u64;

enum {
    QSEECOM_RESULT_SUCCESS = 0,
    QSEECOM_RESULT_INCOMPLETE = 1,
    QSEECOM_RESULT_BLOCKED_ON_LISTENER = 2,
};
#define QSEECOM_RESULT_FAILURE UINT32_MAX
#define QCOM_SCM_VAL 0
#define QCOM_SCM_ARGS(count, ...) (count)
#define dev_dbg(...) ((void)0)
#define dev_err(...) ((void)0)
#define pr_emerg(...) ((void)0)
#define pr_err(...) ((void)0)

struct qcom_scm_desc {
    unsigned owner, svc, cmd, arginfo;
    u64 args[2];
};

struct qcom_scm_qseecom_resp {
    u64 result, resp_type, data;
};

struct exchange {
    struct qcom_scm_desc request;
    struct qcom_scm_qseecom_resp reply;
    int error;
};

static bool qcom_scm_qseecom_call_lock;
static bool qcom_scm_qseecom_listener_gate;
static int (*qcom_scm_qseecom_listener_handler)(u32);
static bool (*qcom_scm_qseecom_listener_known)(u32);
static const struct exchange *exchanges;
static size_t exchange_count, exchange_index, listener_calls;
static int listener_error;

static void mutex_lock(bool *lock)
{
    assert(!*lock);
    *lock = true;
}

static void mutex_unlock(bool *lock)
{
    assert(*lock);
    *lock = false;
}

static int __qcom_scm_qseecom_call(const struct qcom_scm_desc *call,
                                  struct qcom_scm_qseecom_resp *reply)
{
    assert(qcom_scm_qseecom_call_lock);
    assert(exchange_index < exchange_count);
    const struct exchange *expected = &exchanges[exchange_index++];
    if (expected->request.owner == 50)
        assert(qcom_scm_qseecom_listener_gate);
    assert(call->owner == expected->request.owner);
    assert(call->svc == expected->request.svc);
    assert(call->cmd == expected->request.cmd);
    assert(call->arginfo == expected->request.arginfo);
    assert(call->args[0] == expected->request.args[0]);
    assert(call->args[1] == expected->request.args[1]);
    *reply = expected->reply;
    return expected->error;
}

#include "scm_listener.inc"

static bool known_listener(u32 id)
{
    assert(qcom_scm_qseecom_listener_gate);
    assert(!qcom_scm_qseecom_call_lock);
    return id == 10;
}

static int listener(u32 id)
{
    assert(known_listener(id));
    listener_calls++;
    return listener_error;
}

static void replay(const struct exchange *steps, size_t count,
                   int expected_error, size_t expected_listener_calls)
{
    struct qcom_scm_qseecom_resp reply = {};
    exchanges = steps;
    exchange_count = count;
    exchange_index = listener_calls = 0;
    assert(qcom_scm_qseecom_call(&steps[0].request, &reply) == expected_error);
    assert(exchange_index == count);
    assert(listener_calls == expected_listener_calls);
    assert(!qcom_scm_qseecom_listener_gate);
    assert(!qcom_scm_qseecom_call_lock);
    if (!expected_error)
        assert(reply.result == steps[count - 1].reply.result);
}

#define STEPS(steps) (steps), (sizeof(steps) / sizeof((steps)[0]))

int main(void)
{
    const struct exchange blocked_then_incomplete[] = {
        { {48, 0, 1, 0, {}}, {2, 0x123456789, 10}, 0 },
        { {50, 2, 7, 1, {0x123456789, 0}}, {1, 0, 10}, 0 },
        { {50, 2, 3, 2, {10, 0}}, {0, 0, 0}, 0 },
    };
    const struct exchange failed_reply[] = {
        { {48, 0, 1, 0, {}}, {1, 0, 10}, 0 },
        { {50, 2, 3, 2, {10, UINT32_MAX}}, {0, 0, 0}, -EIO },
    };
    const struct exchange missing_listener[] = {
        { {48, 0, 1, 0, {}}, {1, 0, 10}, 0 },
        { {50, 2, 3, 2, {10, UINT32_MAX}}, {UINT32_MAX, 0, 0}, 0 },
    };
    const struct exchange unknown_blocked[] = {
        { {48, 0, 1, 0, {}}, {2, 3, 99}, 0 },
    };

    qcom_scm_qseecom_listener_handler = listener;
    qcom_scm_qseecom_listener_known = known_listener;
    replay(STEPS(blocked_then_incomplete), 0, 1);
    listener_error = -ETIMEDOUT;
    replay(STEPS(failed_reply), -EIO, 1);
    qcom_scm_qseecom_listener_handler = NULL;
    replay(STEPS(missing_listener), 0, 0);
    replay(STEPS(unknown_blocked), -ENODEV, 0);
    puts("QSEE listener continuation: 4 scenarios passed");
}
