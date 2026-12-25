// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

/// Parameters a specification cannot name as they are, and return values it cannot describe.
contract Names {
    mapping(address owner => mapping(address => uint256)) public allowance;
    uint256 public total;

    function set(uint256 total, address, bool result) external {}

    function pair() external view returns (uint256, bool) {
        return (total, true);
    }
}
