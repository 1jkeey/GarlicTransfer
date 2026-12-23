// Test reporter: adds up the time of the top-level tests of each test file
// and writes { file: milliseconds } as JSON (read by scripts/test-node.cjs).
export default async function* timesReporter(source) {
  const times = {};
  for await (const event of source) {
    if ((event.type === 'test:pass' || event.type === 'test:fail') && event.data.nesting === 0 && event.data.file) {
      times[event.data.file] = (times[event.data.file] || 0) + (event.data.details?.duration_ms || 0);
    }
  }
  yield JSON.stringify(times);
}
