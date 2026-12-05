#!/usr/bin/env python3
"""Integrity, completeness and nonreplacement controls for native reference admission."""
import io
import json
from pathlib import Path
import shutil
import tarfile
import tempfile
import unittest
import install_source_pinned_eip8483 as installer

class NativeCorpus(unittest.TestCase):
    def setUp(self):
        self.temporary=tempfile.TemporaryDirectory()
        self.root=Path(self.temporary.name)
        self.bundle=self.root/'bundle'
        shutil.copytree(installer.BUNDLE,self.bundle)
    def tearDown(self):self.temporary.cleanup()
    def test_complete_and_idempotent_addition_preserves_existing_fixture(self):
        output=self.root/'corpus';old=output/'tests/minimal/gloas/retained.bin'
        old.parent.mkdir(parents=True);old.write_bytes(b'unchanged original fixture')
        installer.install(self.bundle,output);installer.install(self.bundle,output)
        self.assertEqual(old.read_bytes(),b'unchanged original fixture')
        self.assertEqual(len(list(output.rglob('pre.ssz_snappy'))),88)
    def test_archive_corruption_is_rejected_before_writes(self):
        (self.bundle/'vectors.tar.gz').write_bytes(b'corrupt archive')
        output=self.root/'untouched'
        with self.assertRaisesRegex(ValueError,'Archive digest'):installer.install(self.bundle,output)
        self.assertFalse(output.exists())
    def test_source_corruption_is_rejected(self):
        (self.bundle/'consensus-specs-66f143ec.tar.gz').write_bytes(b'corrupt source')
        with self.assertRaisesRegex(ValueError,'Archive digest'):installer.verified_files(self.bundle)
    def test_existing_different_profile_is_never_replaced(self):
        output=self.root/'corpus';old=output/'tests/minimal/eip8483/existing.ssz_snappy'
        old.parent.mkdir(parents=True);old.write_bytes(b'existing profile')
        with self.assertRaisesRegex(ValueError,'Refusing to replace'):installer.install(self.bundle,output)
        self.assertEqual(old.read_bytes(),b'existing profile')
        self.assertFalse((output/'tests/mainnet/eip8483').exists())
    def test_omission_cannot_be_hidden_by_updating_file_hashes(self):
        manifest=json.loads((self.bundle/'manifest.json').read_text())
        omitted=next(name for name in manifest['files'] if name.endswith('/pre.ssz_snappy'))
        data=io.BytesIO()
        with tarfile.open(self.bundle/'vectors.tar.gz','r:gz') as source, tarfile.open(fileobj=data,mode='w:gz') as dest:
            for member in source.getmembers():
                if member.name!=omitted:dest.addfile(member,source.extractfile(member))
        contents=data.getvalue();(self.bundle/'vectors.tar.gz').write_bytes(contents)
        manifest['vector_archive']['sha256']=installer.digest(contents);del manifest['files'][omitted]
        (self.bundle/'manifest.json').write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError,'Incomplete native case inventory'):installer.verified_files(self.bundle)

if __name__=='__main__':unittest.main()
