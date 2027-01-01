import { vi } from 'vitest';

interface IMessage {
	type: string;
	id?: string;
	payload?: unknown;
}

/** A `WebSocket` whose server side is driven by the test. */
export class FakeSocket {
	static readonly CONNECTING = 0;
	static readonly OPEN = 1;
	static readonly CLOSING = 2;
	static readonly CLOSED = 3;
	static instances: FakeSocket[] = [];
	/** Delivers the close event on a later tick, as a browser does. */
	static closesLater = false;

	readyState = 0;
	sent: IMessage[] = [];
	onopen: (() => void) | null = null;
	onmessage: ((event: { data: string }) => void) | null = null;
	onerror: ((event: unknown) => void) | null = null;
	onclose: ((event: unknown) => void) | null = null;

	constructor(
		readonly url: string,
		readonly protocol: string,
	) {
		FakeSocket.instances.push(this);
	}

	static open(): FakeSocket[] {
		return FakeSocket.instances.filter((socket) => socket.readyState < FakeSocket.CLOSING);
	}

	/** Opens and acknowledges the newest socket. */
	static async accept(): Promise<FakeSocket> {
		await vi.advanceTimersByTimeAsync(0);
		const socket = FakeSocket.instances.at(-1)!;
		socket.open();
		await vi.advanceTimersByTimeAsync(0);
		socket.receive({ type: 'connection_ack' });
		await vi.advanceTimersByTimeAsync(0);
		return socket;
	}

	open(): void {
		this.readyState = FakeSocket.OPEN;
		this.onopen?.();
	}

	receive(message: IMessage): void {
		this.onmessage?.({ data: JSON.stringify(message) });
	}

	send(data: string): void {
		this.sent.push(JSON.parse(data) as IMessage);
	}

	subscribeId(): string {
		return this.sent.find((message) => message.type === 'subscribe')!.id!;
	}

	fail(): void {
		this.onerror?.({ type: 'error' });
		this.serverClose(1006);
	}

	serverClose(code: number): void {
		this.readyState = FakeSocket.CLOSED;
		this.onclose?.({ code, reason: '', wasClean: false });
	}

	close(code: number): void {
		if (this.readyState >= FakeSocket.CLOSING) return;
		if (FakeSocket.closesLater) {
			this.readyState = FakeSocket.CLOSING;
			setTimeout(() => this.serverClose(code), 10);
			return;
		}
		this.serverClose(code);
	}
}
