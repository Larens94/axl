// Protocol axl-connector/1: one JSON request on stdin, one JSON answer on
// stdout. Only `ok` data or a short `error` code leaves the process.
export async function serve(operations) {
  let text = "";
  for await (const chunk of process.stdin) text += chunk;
  const { operation, config, input } = JSON.parse(text);
  let answer;
  try {
    if (!Object.hasOwn(operations, operation)) throw new Error("operation");
    answer = { ok: await operations[operation](input, config) };
  } catch (error) {
    // Library messages may contain addresses or credentials.
    console.error(`connector ${operation}: ${error.code ?? error.name}`);
    answer = { error: `connector_failed: ${error.code ?? error.name}` };
  }
  process.stdout.write(JSON.stringify(answer), () => process.exit(0));
}
