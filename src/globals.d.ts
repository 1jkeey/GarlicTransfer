// The page is made of scripts that share the global scope: each one puts its
// functions on `window`, or in `module.exports` when a test loads it.
interface Window { [name: string]: any }

declare var module: any;
declare function require(name: string): any;

// The elements are read by ID, whatever their kind: a field, a list, a button...
interface Element { value: any; checked: any; disabled: any; hidden: any; dataset: DOMStringMap; style: CSSStyleDeclaration; focus(options?: FocusOptions): void; click(): void }
interface HTMLElement { open: any; returnValue: any; options: any; selectedOptions: any; placeholder: any; showModal(): void; close(value?: string): void; select(): void }
interface EventTarget { closest(selector: string): any }
interface Event { detail: any; path?: any }
interface File { path?: string }
interface Uint8ArrayConstructor { fromBase64?(text: string): Uint8Array<ArrayBuffer> }
