// The type-aware linter cannot read SFCs: vue-tsc still resolves the real .vue types.
declare module '*.vue' {
    import type { DefineComponent } from 'vue';

    const component: DefineComponent;
    export default component;
}
