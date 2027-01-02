// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

contract Owner {
    address public owner;

    constructor() {
        owner = msg.sender;
    }

    function setOwner(address newOwner) external {
        require(msg.sender == owner);
        owner = newOwner;
    }
}
