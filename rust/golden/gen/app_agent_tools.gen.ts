/** What an agent is told: the tool list the server hands out, word for word (`src/mcp/tools.json` is this list). */
import { test } from 'vitest';
import { Golden } from './_golden';
import { AGENT_TOOLS } from '../../../ui/src/agent/agentDoing.js';

test('app_agent_tools', () => {
  const g = new Golden('app_agent_tools');
  g.add('tools', [], () => AGENT_TOOLS);
  g.write();
});
