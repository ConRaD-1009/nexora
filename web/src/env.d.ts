/** 声明构建器导入 SVG 后返回资源 URL，而非 Vue 组件。 */

declare module '*.svg' {
  const url: string
  export default url
}
