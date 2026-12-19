import { defineCommand } from "@pokit/core"
import { buildSwift } from "./build.swift"
import { container } from "./test.swift"

const test = "swift test --manifest-cache none --sanitize=address --scratch-path"

// XCTest has leaks of its own, so this only fails for memory that the engine
// allocated. Swift frees the rest without help. The option that allows leaks
// also hides other errors from the exit code, so those are looked for too
const linuxScript = `
  export LSAN_OPTIONS=exitcode=0
  if ! ${test} /tmp/build > /tmp/log 2>&1 || grep -q "ERROR: AddressSanitizer" /tmp/log; then
    cat /tmp/log
    exit 1
  fi
  if grep -B 4 -A 8 " in piq_query " /tmp/log; then
    echo "Responses from piq_query were not freed"
    exit 1
  fi
  grep "Executed" /tmp/log
`

export const command = defineCommand({
  label: "Check how the Swift library uses memory",
  description:
    "Runs the Swift tests with AddressSanitizer, which finds memory that is used after it is " +
    "freed. On Linux it also finds memory that is never freed.",
  run: async (r) => {
    await r.run(buildSwift)
    await r.exec(
      process.platform === "linux"
        ? [...container, "bash", "-c", linuxScript]
        : `${test} .build/memory`
    )
  },
})
