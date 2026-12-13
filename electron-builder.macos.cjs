const pkg = require('./package.json');

module.exports = {
  ...pkg.build,
  beforePack: './build/check_macos_python.cjs',
  fileOptions: {
    ...pkg.build.fileOptions,
    extraResources: [
      ...(pkg.build.fileOptions.extraResources || []).filter(resource => resource.to !== 'python'),
      { from: 'build/macos-python', to: 'python', filter: ['**/*', '!**/__pycache__/**', '!**/*.pyc'] },
    ],
  },
  mac: {
    ...pkg.build.mac,
    // Both per-architecture Python trees are intentionally identical in the
    // two Electron inputs. Preserve them instead of trying to lipo them again.
    universal: {
      ...pkg.build.mac.universal,
      x64ArchFiles: 'Contents/Resources/python/**',
    },
  },
};
