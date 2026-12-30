/** The stand-in agent by itself, to open the client in a browser. */
import { Agent } from "./agent.ts";

const agent = new Agent();
const address = await agent.listen(Number(process.env.PORT ?? 9798));
console.log(`${address}/${agent.invite()}`);
