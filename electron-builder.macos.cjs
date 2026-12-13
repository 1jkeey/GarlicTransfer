const pkg = require('./package.json');

module.exports = {
  ...pkg.build,
  beforePack: './build/check_macos_python.cjs',
  extraResources: [
    ...(pkg.build.extraResources || []).filter(resource => resource.to !== 'python'),
    { from: 'build/macos-python', to: 'python', filter: ['**/*', '!**/__pycache__/**', '!**/*.pyc'] },
  ],
  mac: {
    ...pkg.build.mac,
    // Preserve both identical Python trees in the universal merge.
    x64ArchFiles: 'Contents/Resources/python/**',
  },
};
