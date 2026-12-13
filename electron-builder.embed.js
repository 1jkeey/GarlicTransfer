// Embedded Windows Python runtime, preserving the other application resources.
const pkg = require('./package.json');

module.exports = {
  ...pkg.build,
  extraResources: [
    ...(pkg.build.extraResources || []).filter(resource => resource.to !== 'python'),
    {
      from: 'build/python',
      to: 'python',
      filter: ['**/*', '!**/__pycache__/**', '!*.pyc', '!**/*.pdb'],
    },
  ],
};
