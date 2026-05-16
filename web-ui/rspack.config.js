const path = require("path");
const { HtmlRspackPlugin } = require("@rspack/core");

/** @type {import('@rspack/core').Configuration} */
module.exports = {
  entry: "./src/index.tsx",
  output: {
    path: path.resolve(__dirname, "dist"),
    filename: "bundle.[contenthash:8].js",
    clean: true,
    publicPath: "/",
  },
  resolve: {
    extensions: [".tsx", ".ts", ".js"],
  },
  module: {
    rules: [
      {
        test: /\.(ts|tsx)$/,
        exclude: /node_modules/,
        loader: "builtin:swc-loader",
        options: {
          jsc: {
            parser: { syntax: "typescript", tsx: true },
            transform: {
              react: { runtime: "automatic" },
            },
          },
        },
        type: "javascript/auto",
      },
    ],
  },
  plugins: [
    new HtmlRspackPlugin({
      template: "./public/index.html",
      filename: "index.html",
    }),
  ],
  devServer: {
    port: 7701,
    // Only proxy REST API — WS connects directly to :7700 in dev
    proxy: [
      {
        context: ["/api"],
        target: "http://localhost:7700",
        changeOrigin: true,
      },
    ],
    historyApiFallback: true,
    hot: true,
  },
  optimization: {
    minimize: false, // keep readable for dev
  },
};
